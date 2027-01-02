//! Reading crontab-style files.
//!
//! ```text
//! # Comments and blank lines are ignored.
//! TZ=Europe/Amsterdam
//!
//! */5 * * * *        ./scripts/sync.sh
//! 0 3 * * *          pg_dump app > backup.sql
//! @hourly            curl -fsS https://example.com/ping
//! ```
//!
//! A `TZ=` line sets the time zone for the whole file. Other `NAME=value` lines,
//! such as `PATH=` or `SHELL=`, are passed to the jobs as environment variables. Each job line is five
//! cron fields (or one `@macro`) followed by the command.

use crate::schedule::{ParseError, Schedule};
use std::fmt;

#[derive(Debug, Clone)]
pub struct Entry {
    /// 1-based line number in the file.
    pub line: usize,
    pub schedule: Schedule,
    pub command: String,
}

impl Entry {
    /// A short label for logs: the command, cut to 48 characters.
    pub fn label(&self) -> String {
        short(&self.command)
    }
}

/// The command, cut to 48 characters.
pub fn short(command: &str) -> String {
    let c = command.trim();
    if c.chars().count() > 48 {
        format!("{}…", c.chars().take(47).collect::<String>())
    } else {
        c.to_string()
    }
}

#[derive(Debug, Clone, Default)]
pub struct CronFile {
    pub timezone: Option<String>,
    pub entries: Vec<Entry>,
    /// `NAME=value` lines, in file order.
    pub env: Vec<(String, String)>,
    /// `@reboot` jobs as (line, command). They have no schedule: the runner
    /// starts each one once when it starts.
    pub reboot: Vec<(usize, String)>,
}

/// Splits a `NAME=value` line. Job lines never match: they start with a
/// digit, `*` or `@`.
fn assignment(line: &str) -> Option<(String, String)> {
    let (name, value) = line.split_once('=')?;
    let name = name.trim_end();
    let first = name.chars().next()?;
    if !(first.is_ascii_alphabetic() || first == '_')
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let value = value.trim();
    let unquoted = ['"', '\'']
        .iter()
        .find_map(|&q| value.strip_prefix(q)?.strip_suffix(q));
    Some((name.to_string(), unquoted.unwrap_or(value).to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for FileError {}

impl CronFile {
    /// Parses the whole file and reports every bad line, not just the first.
    pub fn parse(text: &str) -> Result<CronFile, Vec<FileError>> {
        let mut file = CronFile::default();
        let mut errors = Vec::new();

        // Notepad and friends may start a file with a byte order mark.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);

        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((name, value)) = assignment(trimmed) {
                if name == "TZ" || name == "CRON_TZ" {
                    // There is one zone per file, so a second one would
                    // silently move the jobs written above it.
                    match &file.timezone {
                        Some(first) if *first != value => errors.push(FileError {
                            line,
                            message: format!(
                                "a second time zone ({value}, after {first}); use one file per zone"
                            ),
                        }),
                        _ => file.timezone = Some(value),
                    }
                } else {
                    file.env.push((name, value));
                }
                continue;
            }

            let (expr, command) = if trimmed.starts_with('@') {
                match trimmed.split_once(char::is_whitespace) {
                    Some((m, rest)) => (m.to_string(), rest.trim().to_string()),
                    None => (trimmed.to_string(), String::new()),
                }
            } else {
                let mut fields = Vec::new();
                let mut rest = trimmed;
                for _ in 0..5 {
                    rest = rest.trim_start();
                    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                    if end == 0 {
                        break;
                    }
                    fields.push(&rest[..end]);
                    rest = &rest[end..];
                }
                (fields.join(" "), rest.trim().to_string())
            };

            if command.is_empty() {
                errors.push(FileError {
                    line,
                    message: "missing command after the schedule".into(),
                });
                continue;
            }
            // Crontabs write a literal `%` as `\%`, as in `date +\%F`.
            let command = command.replace("\\%", "%");
            if expr == "@reboot" {
                file.reboot.push((line, command));
                continue;
            }
            match Schedule::parse(&expr) {
                Ok(schedule) => file.entries.push(Entry {
                    line,
                    schedule,
                    command,
                }),
                Err(ParseError { field, message }) => errors.push(FileError {
                    line,
                    message: format!("{field} field: {message}"),
                }),
            }
        }

        if errors.is_empty() {
            Ok(file)
        } else {
            Err(errors)
        }
    }
}
