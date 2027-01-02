//! # atlas-cron
//!
//! Cron expressions done properly: parsing (or writing them in plain English),
//! next-run times that respect time zones and daylight saving, plain-English explanations, crontab-style files,
//! and a small thread-based job runner.
//!
//! ```
//! use atlas_cron::Schedule;
//! use chrono::{TimeZone, Utc};
//!
//! let s: Schedule = "0 9 * * mon-fri".parse().unwrap();
//! let friday_evening = Utc.with_ymd_and_hms(2026, 12, 18, 18, 0, 0).unwrap();
//! let next = s.next_after(&friday_evening).unwrap();
//! assert_eq!(next.to_rfc3339(), "2026-12-21T09:00:00+00:00"); // Monday
//! assert_eq!(s.explain(), "At 09:00, Monday through Friday");
//! ```

#![forbid(unsafe_code)]
#![warn(missing_debug_implementations)]

pub mod cronfile;
mod english;
mod explain;
pub mod schedule;
pub mod scheduler;

pub use cronfile::{short, CronFile, Entry, FileError};
pub use schedule::{ParseError, Schedule, Upcoming};
pub use scheduler::{Fired, Scheduler, StopHandle};
