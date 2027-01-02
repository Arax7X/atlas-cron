/// `println!`, except that a reader that stops early, as `head` does, ends the
/// program quietly instead of with a panic.
macro_rules! println {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        if let Err(error) = writeln!(std::io::stdout(), $($arg)*) {
            if error.kind() == std::io::ErrorKind::BrokenPipe {
                std::process::exit(141);
            }
            panic!("failed printing to stdout: {error}");
        }
    }};
}

/// `print!`, except that a reader that stops early, as `head` does, ends the
/// program quietly instead of with a panic.
macro_rules! print {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        if let Err(error) = write!(std::io::stdout(), $($arg)*) {
            if error.kind() == std::io::ErrorKind::BrokenPipe {
                std::process::exit(141);
            }
            panic!("failed printing to stdout: {error}");
        }
    }};
}

use atlas_cron::{short, CronFile, Fired, Schedule, Scheduler};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use std::process::{Command, ExitCode};
use std::time::Instant;

const HELP: &str = "\
atlas-cron — cron expressions, next runs and a tiny job runner

USAGE
  atlas-cron explain <EXPR>
  atlas-cron from <ENGLISH> [-n COUNT] [--tz ZONE] [--json]
  atlas-cron next <EXPR> [-n COUNT] [--tz ZONE] [--from TIME] [--json]
  atlas-cron matches <EXPR> <TIME> [--tz ZONE]
  atlas-cron check <FILE> [--tz ZONE]
  atlas-cron run <FILE> [--tz ZONE] [--dry-run]
  atlas-cron agenda <FILE> [--hours N] [--from TIME] [--tz ZONE]

EXAMPLES
  atlas-cron explain \"*/15 9-17 * * mon-fri\"
  atlas-cron from \"every weekday at 9am\"
  atlas-cron from \"every 2 hours between 9am and 5pm on weekdays\" --tz Europe/Amsterdam
  atlas-cron next \"0 9 * * mon\" -n 3 --tz Europe/Amsterdam
  atlas-cron next @daily --from \"2026-03-29 00:30\" --tz Europe/Amsterdam
  atlas-cron check jobs.cron
  atlas-cron run jobs.cron

EXPRESSIONS
  5 fields   minute hour day-of-month month day-of-week
  6 fields   second minute hour day-of-month month day-of-week
  Supports *, ranges (1-5), lists (1,15), steps (*/10, 5/15), names (mon-fri, jan),
  L (last day of the month) and @yearly @monthly @weekly @daily @hourly.

OPTIONS
  --tz ZONE    IANA time zone such as Europe/Amsterdam (default: system zone, or TZ= in the file)
  --from TIME  Start time, RFC 3339 or \"YYYY-MM-DD HH:MM[:SS]\" (default: now)
  -n COUNT     How many runs to list (default: 5)
  --json       Machine-readable output
  --dry-run    Print what would run instead of running it
  --hours N    How far ahead the agenda looks (default: 24)
  --job TEXT   Only agenda jobs whose name or command contains TEXT
  --clashes    Only agenda runs that start at the same time as another

EXIT CODES
  0 success   1 a job or file failed   2 bad arguments or expression
";

#[derive(Clone)]
struct Args {
    positional: Vec<String>,
    tz: Option<String>,
    from: Option<String>,
    count: usize,
    json: bool,
    dry_run: bool,
    hours: u32,
    job: Option<String>,
    clashes: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        positional: vec![],
        tz: None,
        from: None,
        count: 5,
        json: false,
        dry_run: false,
        hours: 24,
        job: None,
        clashes: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--tz" => args.tz = Some(it.next().ok_or("--tz needs a value")?),
            "--from" => args.from = Some(it.next().ok_or("--from needs a value")?),
            "-n" | "--count" => {
                let v = it.next().ok_or("-n needs a value")?;
                args.count = v
                    .parse()
                    .ok()
                    .filter(|n| (1..=1000).contains(n))
                    .ok_or_else(|| format!("-n expects a number from 1 to 1000, got `{v}`"))?;
            }
            "--hours" => {
                let v = it.next().ok_or("--hours needs a value")?;
                args.hours = v
                    .parse()
                    .ok()
                    .filter(|n| (1..=744).contains(n))
                    .ok_or_else(|| format!("--hours expects a number from 1 to 744, got `{v}`"))?;
            }
            "--json" => args.json = true,
            "--clashes" => args.clashes = true,
            "--job" => args.job = Some(it.next().ok_or("--job needs a value")?),
            "--dry-run" => args.dry_run = true,
            "-h" | "--help" => args.positional.insert(0, "help".into()),
            "-V" | "--version" => args.positional.insert(0, "version".into()),
            _ if a.starts_with("--") => return Err(format!("unknown option `{a}`")),
            _ => args.positional.push(a),
        }
    }
    Ok(args)
}

fn parse_tz(name: &str) -> Result<Tz, String> {
    name.parse::<Tz>()
        .map_err(|_| format!("unknown time zone `{name}` (try Europe/Amsterdam or UTC)"))
}

fn parse_from<T: TimeZone>(text: Option<&str>, tz: &T) -> Result<DateTime<T>, String> {
    let Some(text) = text else {
        return Ok(Utc::now().with_timezone(tz));
    };
    if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
        return Ok(dt.with_timezone(tz));
    }
    for fmt in [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(text, fmt) {
            return tz
                .from_local_datetime(&naive)
                .earliest()
                .ok_or_else(|| format!("`{text}` doesn't exist in this time zone (daylight-saving gap)"));
        }
    }
    Err(format!(
        "can't read time `{text}`; use RFC 3339 or \"YYYY-MM-DD HH:MM\""
    ))
}

fn schedule_arg(args: &Args) -> Result<Schedule, String> {
    let expr = args.positional.get(1).ok_or("missing cron expression")?;
    Schedule::parse(expr).map_err(|e| format!("invalid expression `{expr}`: {e}"))
}

fn print_next<T: TimeZone>(s: &Schedule, args: &Args, tz: T, zone: &str) -> Result<(), String>
where
    T::Offset: std::fmt::Display,
{
    let from = parse_from(args.from.as_deref(), &tz)?;
    let runs: Vec<_> = s.upcoming(&from).take(args.count).collect();
    if args.json {
        let items: Vec<String> = runs.iter().map(|t| format!("\"{}\"", t.to_rfc3339())).collect();
        println!(
            "{{\"expression\":\"{}\",\"explanation\":\"{}\",\"timezone\":\"{}\",\"next\":[{}]}}",
            s,
            s.explain().replace('"', "\\\""),
            zone,
            items.join(",")
        );
        return Ok(());
    }
    println!("{}  ({zone})", s.explain());
    if runs.is_empty() {
        println!("  never runs");
    }
    let now = Utc::now();
    for t in &runs {
        let delta = t.with_timezone(&Utc) - now;
        let rel = if args.from.is_none() {
            format!("  in {}", human(delta))
        } else {
            String::new()
        };
        println!("  {}{rel}", t.format("%a %Y-%m-%d %H:%M:%S %:z"));
    }
    Ok(())
}

fn human(d: chrono::Duration) -> String {
    let s = d.num_seconds().max(0);
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m {}s", s / 60, s % 60),
        3600..=86_399 => format!("{}h {}m", s / 3600, (s % 3600) / 60),
        _ => format!("{}d {}h", s / 86_400, (s % 86_400) / 3600),
    }
}

fn load_file(args: &Args) -> Result<(String, CronFile), (u8, String)> {
    let path = args
        .positional
        .get(1)
        .ok_or((2, "missing file path".to_string()))?;
    let text = std::fs::read_to_string(path).map_err(|e| (1, format!("can't read {path}: {e}")))?;
    match CronFile::parse(&text) {
        Ok(f) => Ok((path.clone(), f)),
        Err(errors) => {
            let list: Vec<String> = errors.iter().map(|e| format!("  {path}:{e}")).collect();
            Err((
                2,
                format!("{} problem(s) found:\n{}", errors.len(), list.join("\n")),
            ))
        }
    }
}

fn shell(command: &str) -> Command {
    if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    }
}

fn stamp<T: TimeZone>(tz: &T) -> String
where
    T::Offset: std::fmt::Display,
{
    Utc::now()
        .with_timezone(tz)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

fn run_job<T: TimeZone>(command: &str, label: &str, env: &[(String, String)], tz: &T, dry_run: bool)
where
    T::Offset: std::fmt::Display,
{
    if dry_run {
        println!("[{}] would run: {}", stamp(tz), label);
        return;
    }
    println!("[{}] start  {}", stamp(tz), label);
    let started = Instant::now();
    match shell(command).envs(env.to_vec()).status() {
        Ok(status) => println!(
            "[{}] {} {} ({:.1}s)",
            stamp(tz),
            if status.success() { "done  " } else { "failed" },
            label,
            started.elapsed().as_secs_f32()
        ),
        Err(e) => eprintln!("[{}] error  {}: {e}", stamp(tz), label),
    }
}

fn run_file<T>(file: CronFile, tz: T, zone: String, dry_run: bool) -> Result<(), String>
where
    T: TimeZone + Send + Sync + 'static,
    T::Offset: Send + Sync + std::fmt::Display,
{
    let mut scheduler = Scheduler::new(tz.clone());
    let reboot = file.reboot;
    let env = file.env.clone();
    for entry in file.entries {
        let env = file.env.clone();
        let tz = tz.clone();
        let label = entry.label();
        let command = entry.command.clone();
        let name = format!("{}#{}", label, entry.line);
        scheduler
            .add(name, entry.schedule.as_str(), move || {
                run_job(&command, &label, &env, &tz, dry_run)
            })
            .map_err(|e| e.to_string())?;
    }
    if scheduler.is_empty() && reboot.is_empty() {
        return Err("no jobs in file".into());
    }

    println!(
        "atlas-cron: {} job(s), time zone {zone}. Press Ctrl+C to stop.",
        scheduler.len() + reboot.len()
    );
    for (name, at) in scheduler.upcoming() {
        println!(
            "  next {}  {}",
            at.format("%Y-%m-%d %H:%M:%S"),
            name.rsplit_once('#').map_or(&*name, |p| p.0)
        );
    }

    let at_start: Vec<_> = reboot
        .into_iter()
        .map(|(_, command)| {
            let (env, tz) = (env.clone(), tz.clone());
            std::thread::spawn(move || run_job(&command, &short(&command), &env, &tz, dry_run))
        })
        .collect();

    loop {
        let Some(due) = scheduler.next_due() else {
            // Only `@reboot` jobs: let them finish before leaving.
            for job in at_start {
                let _ = job.join();
            }
            return Ok(());
        };
        let wait = (due - Utc::now()).to_std().unwrap_or_default();
        std::thread::sleep(wait.min(std::time::Duration::from_millis(500)));
        if Utc::now() >= due {
            for fired in scheduler.run_due(Utc::now()) {
                if let Fired::SkippedOverlap(name) = fired {
                    println!(
                        "[{}] skip   {} (previous run still going)",
                        stamp(&tz),
                        name.rsplit_once('#').map_or(&*name, |p| p.0)
                    );
                }
            }
        }
    }
}

fn agenda<T: TimeZone>(file: &CronFile, args: &Args, tz: T) -> Result<(), String>
where
    T::Offset: std::fmt::Display,
{
    const PER_JOB: usize = 2000;
    let from = parse_from(args.from.as_deref(), &tz)?;
    let end = from.clone() + chrono::Duration::hours(args.hours.into());
    let mut runs = Vec::new();
    let mut cut = Vec::new();
    for entry in &file.entries {
        let due = entry.schedule.upcoming(&from).take_while(|t| *t <= end);
        for (i, at) in due.take(PER_JOB + 1).enumerate() {
            if i == PER_JOB {
                cut.push(entry.label());
                break;
            }
            runs.push((at, entry.label()));
        }
    }
    runs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    if args.clashes {
        let times: Vec<_> = runs.iter().map(|r| r.0.clone()).collect();
        let mut i = 0;
        runs.retain(|_| {
            let shared = (i > 0 && times[i - 1] == times[i]) || times.get(i + 1) == Some(&times[i]);
            i += 1;
            shared
        });
    }
    if let Some(wanted) = args.job.as_deref().map(str::to_lowercase) {
        // Narrow to the job, keeping the runs that share a time with it when showing clashes.
        let times: Vec<_> = runs
            .iter()
            .filter(|r| r.1.to_lowercase().contains(&wanted))
            .map(|r| r.0.clone())
            .collect();
        runs.retain(|r| r.1.to_lowercase().contains(&wanted) || (args.clashes && times.contains(&r.0)));
    }
    if args.json {
        let items: Vec<String> = runs
            .iter()
            .map(|(at, label)| {
                let label: String = label
                    .chars()
                    .flat_map(|c| match c {
                        '"' | '\\' => vec!['\\', c],
                        c if c.is_control() => vec![' '],
                        c => vec![c],
                    })
                    .collect();
                format!(
                    "{{\"at\":\"{}\",\"job\":\"{label}\"}}",
                    at.format("%Y-%m-%dT%H:%M:%S%:z")
                )
            })
            .collect();
        println!("[{}]", items.join(","));
        return Ok(());
    }
    for (i, (at, label)) in runs.iter().enumerate() {
        let shared = (i > 0 && runs[i - 1].0 == *at) || runs.get(i + 1).is_some_and(|next| next.0 == *at);
        let mark = if shared { "  [same time]" } else { "" };
        println!("{}  {label}{mark}", at.format("%a %Y-%m-%d %H:%M:%S %:z"));
    }
    println!("{} run(s) in the next {} hour(s)", runs.len(), args.hours);
    for label in cut {
        println!("only the first {PER_JOB} runs of {label} are listed");
    }
    Ok(())
}

fn real_main() -> Result<(), (u8, String)> {
    let args = parse_args().map_err(|e| (2, e))?;
    let usage = |e: String| (2u8, e);
    match args.positional.first().map(String::as_str) {
        None | Some("help") => {
            print!("{HELP}");
            Ok(())
        }
        Some("version") => {
            println!("atlas-cron {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("explain") => {
            let s = schedule_arg(&args).map_err(usage)?;
            println!("{}", s.explain());
            Ok(())
        }
        Some("from") => {
            let text = args.positional[1..].join(" ");
            if text.trim().is_empty() {
                return Err(usage(
                    "describe the schedule, for example: atlas-cron from \"every weekday at 9am\"".into(),
                ));
            }
            let s = Schedule::from_english(&text).map_err(|e| usage(e.message))?;
            if args.json {
                return match &args.tz {
                    Some(name) => print_next(&s, &args, parse_tz(name).map_err(usage)?, name),
                    None => print_next(&s, &args, Local, "local"),
                }
                .map_err(usage);
            }
            println!("{s}");
            match &args.tz {
                Some(name) => print_next(
                    &s,
                    &Args {
                        count: args.count.min(3),
                        ..args.clone()
                    },
                    parse_tz(name).map_err(usage)?,
                    name,
                ),
                None => print_next(
                    &s,
                    &Args {
                        count: args.count.min(3),
                        ..args.clone()
                    },
                    Local,
                    "local",
                ),
            }
            .map_err(usage)
        }
        Some("next") => {
            let s = schedule_arg(&args).map_err(usage)?;
            match &args.tz {
                Some(name) => print_next(&s, &args, parse_tz(name).map_err(usage)?, name),
                None => print_next(&s, &args, Local, "local"),
            }
            .map_err(usage)
        }
        Some("matches") => {
            let s = schedule_arg(&args).map_err(usage)?;
            let time = args
                .positional
                .get(2)
                .ok_or_else(|| usage("missing time, for example \"2026-01-05 09:00\"".into()))?;
            let hit = match &args.tz {
                Some(name) => {
                    let tz = parse_tz(name).map_err(usage)?;
                    s.matches(&parse_from(Some(time), &tz).map_err(usage)?)
                }
                None => s.matches(&parse_from(Some(time), &Local).map_err(usage)?),
            };
            if hit {
                println!("yes: {} runs at {time}", s);
                Ok(())
            } else {
                Err((1, format!("no: {s} does not run at {time}")))
            }
        }
        Some("check") => {
            let (path, file) = load_file(&args)?;
            let zone = args.tz.clone().or(file.timezone.clone());
            println!(
                "{path}: {} job(s) OK{}",
                file.entries.len() + file.reboot.len(),
                zone.as_ref()
                    .map(|z| format!(", time zone {z}"))
                    .unwrap_or_default()
            );
            for (line, command) in &file.reboot {
                println!(
                    "  line {line:<3} {:<22} {}\n            Once, when `run` starts",
                    "@reboot",
                    short(command)
                );
            }
            for e in &file.entries {
                let next = match &zone {
                    Some(z) => {
                        let tz = parse_tz(z).map_err(usage)?;
                        e.schedule
                            .next_after(&Utc::now().with_timezone(&tz))
                            .map(|t| t.format("%Y-%m-%d %H:%M %Z").to_string())
                    }
                    None => e
                        .schedule
                        .next_after(&Local::now())
                        .map(|t| t.format("%Y-%m-%d %H:%M").to_string()),
                };
                println!(
                    "  line {:<3} {:<22} {}\n            {}  next: {}",
                    e.line,
                    e.schedule.as_str(),
                    e.label(),
                    e.schedule.explain(),
                    next.unwrap_or_else(|| "never".into())
                );
            }
            Ok(())
        }
        Some("agenda") => {
            let (_, file) = load_file(&args)?;
            match args.tz.clone().or(file.timezone.clone()) {
                Some(z) => agenda(&file, &args, parse_tz(&z).map_err(usage)?),
                None => agenda(&file, &args, Local),
            }
            .map_err(usage)
        }
        Some("run") => {
            let (_, file) = load_file(&args)?;
            let zone = args.tz.clone().or(file.timezone.clone());
            match zone {
                Some(z) => {
                    let tz = parse_tz(&z).map_err(usage)?;
                    run_file(file, tz, z, args.dry_run)
                }
                None => run_file(file, Local, "local".into(), args.dry_run),
            }
            .map_err(|e| (1, e))
        }
        Some(other) => Err((2, format!("unknown command `{other}`. Run `atlas-cron --help`."))),
    }
}

fn main() -> ExitCode {
    match real_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, msg)) => {
            eprintln!("error: {msg}");
            ExitCode::from(code)
        }
    }
}
