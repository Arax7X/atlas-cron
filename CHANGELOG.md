# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-18

### Added
- Cron parser: five or six fields, ranges, lists, steps, month and weekday names, wrap-around ranges, `L`, `7` as Sunday, and macros.
- `Schedule::next_after`, `upcoming` and `matches`, working in any `chrono` time zone with daylight-saving handling that matches classic cron.
- `Schedule::explain` for plain-English descriptions.
- Crontab-style file parser with `TZ=` support that reports every bad line.
- `Scheduler`: a thread-based job runner with overlap protection and a stop handle.
- `atlas-cron` CLI with `explain`, `next` (including `--json`), `check` and `run`.
- CI on Linux, macOS and Windows, plus release builds for four targets.

[Unreleased]: https://github.com/Arax7X/atlas-cron/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/Arax7X/atlas-cron/releases/tag/v0.1.0
