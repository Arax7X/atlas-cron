# atlas-cron

**Cron expressions done properly: next runs across time zones and daylight saving, plain-English explanations, crontab-style files, and a small job runner, as a Rust library and a single CLI binary.**

```console
$ atlas-cron from "every 15 minutes on weekdays between 9am and 5pm"
*/15 9-16 * * mon-fri
Every 15 minutes, between 09:00 and 16:59, Monday through Friday  (local)
  Tue 2026-12-22 09:00:00 +01:00  in 5h 25m
  …

$ atlas-cron explain "*/15 9-17 * * mon-fri"
Every 15 minutes, between 09:00 and 17:59, Monday through Friday

$ atlas-cron next "30 2 * * *" -n 3 --tz Europe/Amsterdam --from "2026-03-28 12:00"
At 02:30  (Europe/Amsterdam)
  Sun 2026-03-29 03:00:00 +02:00     ← clocks jump 02:00 → 03:00, so it runs right after
  Mon 2026-03-30 02:30:00 +02:00
  Tue 2026-03-31 02:30:00 +02:00
```

## Why

Cron is everywhere, and so are the bugs around it: backups that silently skip the night the clocks change, jobs that run twice in autumn, and expressions nobody can read six months later. atlas-cron makes those cases explicit and tested.

- **Daylight-saving safe.** A time skipped by spring-forward runs right after the jump. A time repeated in autumn runs once. Covered by tests for Europe and the US.
- **Write it in English.** `from` turns "every weekday at 9am" into `0 9 * * mon-fri`, and it says plainly when something can't be expressed in cron (such as 9:00 *and* 17:30 in one schedule) instead of guessing.
- **Readable.** `explain` turns any expression into plain English, which is useful in code review and in dashboards.
- **Complete syntax.** Five or six fields (seconds), ranges, lists, steps, `mon-fri` and `jan` names, wrap-around ranges like `fri-mon`, `L` for the last day of the month, `7` as Sunday, and `@daily`-style macros.
- **Classic semantics.** When both day-of-month and day-of-week are set, either can match; if one starts with `*` (like `*/2`), both must. This is what Vixie cron does.
- **Clear errors.** Mistakes name the field and the reason, and `check` reports every bad line in a file at once.
- **Small and safe.** Pure Rust, `unsafe` forbidden, and only `chrono` (plus `chrono-tz` for the CLI).

## Install

```bash
cargo install --git https://github.com/Arax7X/atlas-cron
```

Or download a prebuilt binary for Linux, macOS or Windows from [Releases](https://github.com/Arax7X/atlas-cron/releases).

## CLI

| Command | What it does |
| --- | --- |
| `atlas-cron from <ENGLISH> [-n 3] [--tz ZONE] [--json]` | Writes the cron expression for a plain-English schedule, explains it and shows the next runs |
| `atlas-cron explain <EXPR>` | Describes the schedule in plain English |
| `atlas-cron next <EXPR> [-n 5] [--tz ZONE] [--from TIME] [--json]` | Lists upcoming run times |
| `atlas-cron check <FILE>` | Validates a crontab-style file and shows each job's next run |
| `atlas-cron run <FILE> [--tz ZONE] [--dry-run]` | Runs the file's jobs in the foreground |

Exit codes: `0` success, `1` runtime failure, `2` bad arguments or expression, so it slots into scripts and CI.

### Job files

```cron
# jobs.cron
TZ=Europe/Amsterdam

*/15 9-17 * * mon-fri  curl -fsS https://example.com/health > /dev/null
30   2    * * *        pg_dump app > "backup-$(date +%F).sql"
0    18   L * *        ./scripts/month-end.sh
```

```console
$ atlas-cron run jobs.cron
atlas-cron: 3 job(s), time zone Europe/Amsterdam. Press Ctrl+C to stop.
[2026-12-18 09:00:00] start  curl -fsS https://example.com/health > /dev/null
[2026-12-18 09:00:00] done   curl -fsS https://example.com/health > /dev/null (0.2s)
[2026-12-18 09:15:00] start  curl -fsS https://example.com/health > /dev/null
[2026-12-18 09:15:00] done   curl -fsS https://example.com/health > /dev/null (0.3s)
```

If a job is still running when it comes due again, that run is skipped instead of piling up. See [`examples/jobs.cron`](examples/jobs.cron).

## Library

```toml
[dependencies]
atlas-cron = { git = "https://github.com/Arax7X/atlas-cron", default-features = false }
chrono = "0.4"
chrono-tz = "0.10"   # only needed for named zones such as Europe/Amsterdam
```

```rust
use atlas_cron::{Schedule, Scheduler};
use chrono::Utc;

// Parse, explain, and find the next runs
let s: Schedule = "0 9 * * mon-fri".parse()?;
println!("{}", s.explain());                     // At 09:00, Monday through Friday
for t in s.upcoming(&Utc::now()).take(3) {
    println!("{t}");
}

// Run closures on schedules (each run gets its own thread)
let mut scheduler = Scheduler::new(chrono_tz::Europe::Amsterdam);
scheduler.add("heartbeat", "*/10 * * * * *", || println!("alive"))?;
scheduler.run();
```

`next_after` works with any `chrono` time zone: `Utc`, `Local`, `FixedOffset` or `chrono_tz::Tz`. For your own loop or for tests, `Scheduler::run_due(now)` runs whatever is due at a given instant. Try `cargo run --example heartbeat`.

## Plain-English schedules

| You write | You get |
| --- | --- |
| every 15 minutes | `*/15 * * * *` |
| every weekday at 9am | `0 9 * * mon-fri` |
| at 9am and 5pm | `0 9,17 * * *` |
| every monday and friday at 8 am | `0 8 * * mon,fri` |
| weekends at 10am | `0 10 * * sun,sat` |
| every 2 hours between 9am and 5pm | `0 9-16/2 * * *` |
| every 15 minutes on weekdays between 9am and 5pm | `*/15 9-16 * * mon-fri` |
| on the 1st and 15th at noon | `0 12 1,15 * *` |
| on the last day of the month at 18:00 | `0 18 L * *` |
| every year on march 3rd | `0 0 3 3 *` |
| every 10 seconds | `*/10 * * * * *` |

"Between 9am and 5pm" means up to 16:59, so nothing fires at 17:00 sharp. In Rust, use `Schedule::from_english("every weekday at 9am")`.

## Expression reference

```
┌───────────── second (0-59, optional)
│ ┌─────────── minute (0-59)
│ │ ┌───────── hour (0-23)
│ │ │ ┌─────── day of month (1-31, or L)
│ │ │ │ ┌───── month (1-12 or jan-dec)
│ │ │ │ │ ┌─── day of week (0-7 or sun-sat; 0 and 7 are Sunday)
* * * * * *
```

| Syntax | Meaning | Example |
| --- | --- | --- |
| `*` | every value | `* * * * *` every minute |
| `a-b` | range | `9-17` |
| `a,b` | list | `1,15` |
| `*/n`, `a/n` | step | `*/15`, `5/15` |
| `L` | last day of month, alone or in a list | `0 0 L * *`, `0 0 15,L * *` |
| `@yearly` `@monthly` `@weekly` `@daily` `@hourly` | macros | `@daily` |

## Development

```bash
cargo test                                  # unit, integration and doc tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

CI runs on Linux, macOS and Windows. Publishing a release on GitHub builds binaries for all three and attaches them automatically.

## License

[MIT](LICENSE) © 2026 [Arax7X](https://github.com/Arax7X)

An `@reboot` line in a job file runs once when `run` starts. `\%` in a command is read as `%`, as cron does.

## Checking times

`atlas-cron matches "0 9 * * *" "2026-01-05 09:00"` exits 0 if the schedule runs then. `atlas-cron agenda jobs.cron --hours 48` lists every run and marks jobs that start together.

## Agenda as JSON

```sh
atlas-cron agenda jobs.cron --hours 48 --json
```

## Narrowing the agenda

```sh
atlas-cron agenda jobs.cron --job backup
atlas-cron agenda jobs.cron --clashes
```
