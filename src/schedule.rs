//! Parsing cron expressions and finding the next time they fire.

use chrono::{DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use std::fmt;
use std::str::FromStr;

/// A parse error with the field it happened in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub field: &'static str,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} field: {}", self.field, self.message)
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Second,
    Minute,
    Hour,
    DayOfMonth,
    Month,
    DayOfWeek,
}

impl Kind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Second => "second",
            Kind::Minute => "minute",
            Kind::Hour => "hour",
            Kind::DayOfMonth => "day-of-month",
            Kind::Month => "month",
            Kind::DayOfWeek => "day-of-week",
        }
    }

    fn range(self) -> (u32, u32) {
        match self {
            Kind::Second | Kind::Minute => (0, 59),
            Kind::Hour => (0, 23),
            Kind::DayOfMonth => (1, 31),
            Kind::Month => (1, 12),
            Kind::DayOfWeek => (0, 7),
        }
    }

    fn names(self) -> &'static [&'static str] {
        match self {
            Kind::Month => &[
                "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
            ],
            Kind::DayOfWeek => &["sun", "mon", "tue", "wed", "thu", "fri", "sat"],
            _ => &[],
        }
    }

    fn name_offset(self) -> u32 {
        match self {
            Kind::Month => 1,
            _ => 0,
        }
    }
}

/// One field of a cron expression, stored as a bit set of allowed values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) bits: u64,
    /// `*` or `?` was used, so this field doesn't restrict anything.
    pub(crate) any: bool,
    /// The original text, used for explanations.
    pub(crate) raw: String,
}

impl Field {
    /// The field was written starting with `*`, such as `*` or `*/2`.
    pub(crate) fn starred(&self) -> bool {
        self.raw.starts_with(['*', '?'])
    }

    fn has(&self, v: u32) -> bool {
        self.bits & (1u64 << v) != 0
    }

    pub(crate) fn values(&self) -> Vec<u32> {
        (0..64).filter(|v| self.has(*v)).collect()
    }

    fn parse(raw: &str, kind: Kind) -> Result<Field, ParseError> {
        let err = |message: String| ParseError {
            field: kind.name(),
            message,
        };
        let (lo, hi) = kind.range();
        let text = raw.trim().to_ascii_lowercase();
        if text.is_empty() {
            return Err(err("is empty".into()));
        }
        let any = text == "*" || text == "?";
        let mut bits = 0u64;

        for part in text.split(',') {
            let (range, step) = match part.split_once('/') {
                Some((r, s)) => {
                    let step: u32 = s
                        .parse()
                        .map_err(|_| err(format!("step `{s}` is not a number")))?;
                    if step == 0 {
                        return Err(err("step can't be 0".into()));
                    }
                    (r, step)
                }
                None => (part, 1),
            };

            let (start, end) = if range == "*" || range == "?" {
                (lo, if kind == Kind::DayOfWeek { 6 } else { hi })
            } else if let Some((a, b)) = range.split_once('-') {
                (value(a, kind).map_err(err)?, value(b, kind).map_err(err)?)
            } else {
                let v = value(range, kind).map_err(err)?;
                // `5/15` means "from 5, every 15".
                (v, if part.contains('/') { hi } else { v })
            };

            if start < lo || end > hi {
                return Err(err(format!("`{range}` is outside {lo}-{hi}")));
            }

            if start <= end {
                let mut v = start;
                while v <= end {
                    bits |= 1 << v;
                    v += step;
                }
            } else if kind == Kind::DayOfWeek || kind == Kind::Month || kind == Kind::Hour {
                // Wrap-around ranges such as `fri-mon` or `22-2`.
                let top = if kind == Kind::DayOfWeek { 6 } else { hi };
                let mut v = start;
                let mut n = 0;
                loop {
                    bits |= 1 << v;
                    if v == end {
                        break;
                    }
                    for _ in 0..step {
                        v = if v >= top { lo } else { v + 1 };
                        n += 1;
                    }
                    if n > 64 {
                        break;
                    }
                }
            } else {
                return Err(err(format!("range `{range}` runs backwards")));
            }
        }

        if kind == Kind::DayOfWeek && bits & (1 << 7) != 0 {
            bits = (bits & !(1 << 7)) | 1; // 7 is Sunday too
        }
        Ok(Field {
            bits,
            any,
            raw: raw.trim().to_string(),
        })
    }
}

fn value(token: &str, kind: Kind) -> Result<u32, String> {
    if let Ok(n) = token.parse::<u32>() {
        return Ok(n);
    }
    let names = kind.names();
    if token.len() >= 3 {
        // `mon`, `monda` and `monday` are fine; `month` is not a day.
        let full: &[&str] = match kind {
            Kind::Month => &[
                "january",
                "february",
                "march",
                "april",
                "may",
                "june",
                "july",
                "august",
                "september",
                "october",
                "november",
                "december",
            ],
            _ => &[
                "sunday",
                "monday",
                "tuesday",
                "wednesday",
                "thursday",
                "friday",
                "saturday",
            ],
        };
        if let Some(i) = names
            .iter()
            .zip(full)
            .position(|(n, long)| token.starts_with(n) && long.starts_with(token))
        {
            return Ok(i as u32 + kind.name_offset());
        }
    }
    Err(format!("`{token}` is not a valid value"))
}

/// A parsed cron schedule.
///
/// Accepts the classic five fields (`minute hour day month weekday`), an optional
/// leading seconds field (six fields), names like `mon-fri` and `jan`, steps,
/// ranges, lists, `L` for the last day of the month, and the macros
/// `@yearly`, `@monthly`, `@weekly`, `@daily`, `@hourly`.
///
/// ```
/// use atlas_cron::Schedule;
/// let s: Schedule = "*/15 9-17 * * mon-fri".parse().unwrap();
/// assert!(s.to_string().contains("mon-fri"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub(crate) second: Field,
    pub(crate) minute: Field,
    pub(crate) hour: Field,
    pub(crate) dom: Field,
    pub(crate) month: Field,
    pub(crate) dow: Field,
    /// `L` in day-of-month: the last day of each month.
    pub(crate) last_day: bool,
    pub(crate) has_seconds: bool,
    source: String,
}

impl Schedule {
    /// Parses an expression. Same as `expr.parse::<Schedule>()`.
    pub fn parse(expr: &str) -> Result<Schedule, ParseError> {
        expr.parse()
    }

    /// The expression as written (macros expanded).
    pub fn as_str(&self) -> &str {
        &self.source
    }

    /// Whether this schedule includes a seconds field.
    pub fn has_seconds(&self) -> bool {
        self.has_seconds
    }

    /// The next time strictly after `after`, in the same time zone.
    ///
    /// Daylight saving is handled the way classic cron does it: a time that
    /// doesn't exist because the clocks jumped forward fires right after the
    /// jump, and a time that happens twice because the clocks went back fires
    /// once, at the first occurrence.
    /// Returns `None` if the schedule never matches (for example `0 0 30 2 *`).
    pub fn next_after<Tz: TimeZone>(&self, after: &DateTime<Tz>) -> Option<DateTime<Tz>> {
        let tz = after.timezone();
        let mut local = after.naive_local();
        // Enough to step over a whole repeated hour (or two) second by second.
        for _ in 0..10_000 {
            let candidate = self.next_naive(local)?;
            match tz.from_local_datetime(&candidate) {
                LocalResult::Single(dt) if dt > *after => return Some(dt),
                LocalResult::Ambiguous(first, _) if first > *after => return Some(first),
                LocalResult::None => {
                    // Spring-forward gap: fire at the first real instant after it.
                    let mut probe = candidate;
                    for _ in 0..(4 * 60) {
                        probe += Duration::minutes(1);
                        if let Some(dt) = tz.from_local_datetime(&probe).earliest() {
                            let dt = dt.with_timezone(&tz);
                            let start = tz
                                .from_local_datetime(&probe.with_minute(0)?.with_second(0)?)
                                .earliest()
                                .unwrap_or(dt.clone());
                            let at = if start > *after { start } else { dt };
                            if at > *after {
                                return Some(at);
                            }
                            break;
                        }
                    }
                    local = candidate;
                }
                _ => local = candidate,
            }
        }
        None
    }

    /// An endless iterator of upcoming fire times after `after`.
    pub fn upcoming<Tz: TimeZone>(&self, after: &DateTime<Tz>) -> Upcoming<'_, Tz> {
        Upcoming {
            schedule: self,
            cursor: Some(after.clone()),
        }
    }

    /// Whether this schedule fires at `at` (to the second). Daylight saving is
    /// handled as in [`Schedule::next_after`].
    pub fn matches<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> bool {
        // Not `with_nanosecond`, which gives up on a repeated autumn time.
        let whole = at.clone() - Duration::nanoseconds(at.timestamp_subsec_nanos().into());
        let just_before = whole.clone() - Duration::seconds(1);
        self.next_after(&just_before) == Some(whole)
    }

    fn day_matches(&self, date: NaiveDate) -> bool {
        let dom_hit = if self.last_day {
            !date.succ_opt().is_some_and(|d| d.month() == date.month())
                || (!self.dom.any && self.dom.has(date.day()))
        } else {
            self.dom.has(date.day())
        };
        let dow_hit = self.dow.has(date.weekday().num_days_from_sunday());
        // Classic cron rule: either field may match, unless one of them starts
        // with `*` (also `*/2`), and then both have to.
        if self.dom.starred() || self.dow.starred() {
            dom_hit && dow_hit
        } else {
            dom_hit || dow_hit
        }
    }

    /// Next matching naive (wall-clock) time strictly after `after`.
    fn next_naive(&self, after: NaiveDateTime) -> Option<NaiveDateTime> {
        let mut t = after.with_nanosecond(0)? + Duration::seconds(1);
        let limit = after.year() + 8;
        loop {
            if t.year() > limit {
                return None;
            }
            if !self.month.has(t.month()) {
                let (y, m) = if t.month() == 12 {
                    (t.year() + 1, 1)
                } else {
                    (t.year(), t.month() + 1)
                };
                t = NaiveDate::from_ymd_opt(y, m, 1)?.and_hms_opt(0, 0, 0)?;
                continue;
            }
            if !self.day_matches(t.date()) {
                t = t.date().succ_opt()?.and_hms_opt(0, 0, 0)?;
                continue;
            }
            if !self.hour.has(t.hour()) {
                t = t.with_minute(0)?.with_second(0)? + Duration::hours(1);
                continue;
            }
            if !self.minute.has(t.minute()) {
                t = t.with_second(0)? + Duration::minutes(1);
                continue;
            }
            if !self.second.has(t.second()) {
                t += Duration::seconds(1);
                continue;
            }
            return Some(t);
        }
    }
}

/// Iterator returned by [`Schedule::upcoming`].
#[derive(Debug)]
pub struct Upcoming<'a, Tz: TimeZone> {
    schedule: &'a Schedule,
    cursor: Option<DateTime<Tz>>,
}

impl<Tz: TimeZone> Iterator for Upcoming<'_, Tz> {
    type Item = DateTime<Tz>;
    fn next(&mut self) -> Option<Self::Item> {
        let next = self.schedule.next_after(self.cursor.as_ref()?);
        self.cursor = next.clone();
        next
    }
}

fn expand_macro(expr: &str) -> Option<&'static str> {
    Some(match expr {
        "@yearly" | "@annually" => "0 0 1 1 *",
        "@monthly" => "0 0 1 * *",
        "@weekly" => "0 0 * * 0",
        "@daily" | "@midnight" => "0 0 * * *",
        "@hourly" => "0 * * * *",
        _ => return None,
    })
}

impl FromStr for Schedule {
    type Err = ParseError;

    fn from_str(expr: &str) -> Result<Self, Self::Err> {
        let trimmed = expr.trim();
        let lowered = trimmed.to_ascii_lowercase();
        let source = if lowered.starts_with('@') {
            expand_macro(&lowered).ok_or_else(|| ParseError {
                field: "expression",
                message: format!("unknown macro `{trimmed}`"),
            })?
        } else {
            trimmed
        };

        let parts: Vec<&str> = source.split_whitespace().collect();
        let (sec, rest) = match parts.len() {
            5 => ("0", &parts[..]),
            6 => (parts[0], &parts[1..]),
            n => {
                return Err(ParseError {
                    field: "expression",
                    message: format!("expected 5 or 6 fields, found {n}"),
                })
            }
        };

        let dom_raw = rest[2].trim();
        // `L` may stand alone or in a list, such as `15,L`.
        let numbers: Vec<&str> = dom_raw
            .split(',')
            .filter(|p| !p.eq_ignore_ascii_case("l"))
            .collect();
        let last_day = numbers.len() < dom_raw.split(',').count();
        let dom = if !last_day {
            Field::parse(dom_raw, Kind::DayOfMonth)?
        } else if numbers.is_empty() {
            Field {
                bits: 0,
                any: false,
                raw: "L".into(),
            }
        } else {
            if numbers.iter().any(|p| p.contains(['*', '?'])) {
                return Err(ParseError {
                    field: Kind::DayOfMonth.name(),
                    message: "`L` can only be listed with dates, such as `15,L`".into(),
                });
            }
            Field::parse(&numbers.join(","), Kind::DayOfMonth)?
        };

        Ok(Schedule {
            second: Field::parse(sec, Kind::Second)?,
            minute: Field::parse(rest[0], Kind::Minute)?,
            hour: Field::parse(rest[1], Kind::Hour)?,
            dom,
            month: Field::parse(rest[3], Kind::Month)?,
            dow: Field::parse(rest[4], Kind::DayOfWeek)?,
            last_day,
            has_seconds: parts.len() == 6,
            source: parts.join(" "),
        })
    }
}

impl fmt::Display for Schedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.source)
    }
}
