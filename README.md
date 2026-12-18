# atlas-cron

**Cron expressions done properly: next runs across time zones and daylight saving, plain-English explanations, crontab-style files, and a small job runner, as a Rust library and a single CLI binary.**

[![CI](https://github.com/Arax7X/atlas-cron/actions/workflows/ci.yml/badge.svg)](https://github.com/Arax7X/atlas-cron/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/rust-stable-ef6f86)
![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-7fdcef)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

```console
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
- **Readable.** `explain` turns any expression into plain English, which is useful in code review and in dashboards.
- **Complete syntax.** Five or six fields (seconds), ranges, lists, steps, `mon-fri` and `jan` names, wrap-around ranges like `fri-mon`, `L` for the last day of the month, `7` as Sunday, and `@daily`-style macros.
- **Classic semantics.** When both day-of-month and day-of-week are set, either can match, just like Vixie cron.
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
| `L` | last day of month | `0 0 L * *` |
| `@yearly` `@monthly` `@weekly` `@daily` `@hourly` | macros | `@daily` |

## Development

```bash
cargo test                                  # unit, integration and doc tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

CI runs on Linux, macOS and Windows. Publishing a release on GitHub builds binaries for all three and attaches them automatically.

## License

[MIT](LICENSE) © 2026 Anastacia ([Arax7X](https://github.com/Arax7X))
