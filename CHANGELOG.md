# Changelog

## Unreleased

- `@reboot` lines are accepted; `run` starts them once when it starts.
- `\%` in a job file command is read as `%`, as cron does, so lines copied from a crontab work.
- "every evening at 12" and "every morning at 12" are refused, instead of running at noon and at midnight; write "midnight" or "noon".
- `explain` no longer leaves out the seconds when the hours repeat in steps, as in `*/10 0 */6 * * *`.
- Cutting the output short, as with `| head`, no longer ends in a panic.
- Understand "every 3 months" (also 2, 4 and 6).
- Understand "quarterly".
- Understand "hourly at 15 past".
- Understand "every morning at 7" and evenings.
- Understand "every half hour" and "every quarter hour".
- "every weekday on the 1st" is refused instead of running every weekday and on the 1st; join them with "and" to get both.
- A date together with "the last day of the month" now runs on both instead of dropping the date, and lists such as `15,L` work in expressions.
- Ranges written with a hyphen, such as "mon-fri" or "from 9am-5pm", are understood.
- "every friday on the 13th" is refused like "friday the 13th".
- Phrases such as "every month on friday" or "every week on the 1st" are refused instead of running far too often.
- A job file that starts with a byte order mark is read, not rejected.
- Month ranges such as "january through march" are understood.
- "first monday" and "friday the 13th" are rejected, since cron would run them far too often.
- A bare number such as "at 9" is rejected instead of being read as the 9th of the month.
- Times written as "17.30" or "9 a.m." are understood.
- "from monday through friday" can come before a time window.
- Plain English understands day ranges such as "monday through friday".
- Words that only start like a day or month name, such as `month`, are rejected.
- Steps that do not divide evenly, such as `*/45`, are explained by their real times.
- The agenda marks jobs that start at the same moment.
- `agenda` command: every run of every job in the next hours, in order.
- `matches` command: does a schedule run at a given time? Exit code 0 or 1.

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## 0.2.1

- `MAILTO=`, `PATH=` and other `NAME=value` lines are accepted and passed to jobs
- `-n` must be between 1 and 1000 instead of hanging or printing "never runs"

## [Unreleased]

## [0.2.0] - 2026-12-22

### Added
- Plain-English schedules: `Schedule::from_english` and the `atlas-cron from` command turn phrases like "every weekday at 9am" or "every 2 hours between 9am and 5pm" into cron expressions, with clear errors for schedules cron can't express.

### Changed
- Explanations read more naturally: "At the start of every hour, between 09:00 and 17:59", and weekends as "Saturday and Sunday".

## [0.1.0] - 2026-12-18

### Added
- Cron parser: five or six fields, ranges, lists, steps, month and weekday names, wrap-around ranges, `L`, `7` as Sunday, and macros.
- `Schedule::next_after`, `upcoming` and `matches`, working in any `chrono` time zone with daylight-saving handling that matches classic cron.
- `Schedule::explain` for plain-English descriptions.
- Crontab-style file parser with `TZ=` support that reports every bad line.
- `Scheduler`: a thread-based job runner with overlap protection and a stop handle.
- `atlas-cron` CLI with `explain`, `next` (including `--json`), `check` and `run`.
- CI on Linux, macOS and Windows, plus release builds for four targets.

[Unreleased]: https://github.com/Arax7X/atlas-cron/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/Arax7X/atlas-cron/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Arax7X/atlas-cron/releases/tag/v0.1.0
