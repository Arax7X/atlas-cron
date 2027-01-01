//! Plain-English descriptions of schedules.

use crate::schedule::{Field, Schedule};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// Turns sorted values into "1, 2 and 5" or "1 through 5" for unbroken runs.
fn join_values(values: &[u32], label: impl Fn(u32) -> String) -> String {
    if values.is_empty() {
        return String::new();
    }
    let mut groups: Vec<String> = Vec::new();
    let mut i = 0;
    while i < values.len() {
        let mut j = i;
        while j + 1 < values.len() && values[j + 1] == values[j] + 1 {
            j += 1;
        }
        if j - i >= 2 {
            groups.push(format!("{} through {}", label(values[i]), label(values[j])));
        } else {
            for v in &values[i..=j] {
                groups.push(label(*v));
            }
        }
        i = j + 1;
    }
    match groups.len() {
        1 => groups.remove(0),
        _ => {
            let last = groups.pop().unwrap();
            format!("{} and {}", groups.join(", "), last)
        }
    }
}

fn step(raw: &str) -> Option<u32> {
    raw.strip_prefix("*/").and_then(|s| s.parse().ok())
}

/// The step, only when it really is evenly spaced: `*/45` minutes runs at :00 and
/// :45, so it is not "every 45 minutes". `size` is the length of the cycle.
fn every(raw: &str, size: u32) -> Option<u32> {
    step(raw).filter(|n| size.checked_rem(*n) == Some(0))
}

fn plural(n: u32, unit: &str) -> String {
    if n == 1 {
        format!("every {unit}")
    } else {
        format!("every {n} {unit}s")
    }
}

fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

fn single(field: &Field) -> Option<u32> {
    let v = field.values();
    (v.len() == 1).then(|| v[0])
}

impl Schedule {
    /// Describes the schedule in plain English.
    ///
    /// ```
    /// use atlas_cron::Schedule;
    /// let s: Schedule = "30 9 * * mon-fri".parse().unwrap();
    /// assert_eq!(s.explain(), "At 09:30, Monday through Friday");
    /// ```
    pub fn explain(&self) -> String {
        let mut parts = vec![self.explain_time()];

        let dom = if self.last_day {
            let extra = (!self.dom.any && self.dom.bits != 0)
                .then(|| format!(" and the {}", join_values(&self.dom.values(), ordinal)));
            Some(format!(
                "on the last day{} of the month",
                extra.unwrap_or_default()
            ))
        } else if !self.dom.any {
            Some(match step(&self.dom.raw) {
                Some(n) => format!("{} of the month", plural(n, "day")),
                None => format!("on the {} of the month", join_values(&self.dom.values(), ordinal)),
            })
        } else {
            None
        };

        let dow = (!self.dow.any).then(|| {
            let days = self.dow.values();
            if days == [0, 6] {
                "Saturday and Sunday".to_string()
            } else {
                join_values(&days, |d| DAYS[d as usize].to_string())
            }
        });

        match (dom, dow) {
            (Some(d), Some(w)) if self.dom.starred() || self.dow.starred() => {
                parts.push(format!("{d}, only on {w}"))
            }
            (Some(d), Some(w)) => parts.push(format!("{d} or on {w}")),
            (Some(d), None) => parts.push(d),
            (None, Some(w)) => parts.push(w),
            (None, None) => {}
        }

        if !self.month.any {
            parts.push(format!(
                "in {}",
                join_values(&self.month.values(), |m| MONTHS[m as usize - 1].to_string())
            ));
        }
        parts.join(", ")
    }

    fn explain_time(&self) -> String {
        let sec_zero = self.second.bits == 1;
        let (min, hour) = (&self.minute, &self.hour);

        // Fixed clock times, e.g. "At 09:00 and 17:30".
        if sec_zero
            && !min.any
            && !hour.any
            && every(&min.raw, 60).is_none()
            && every(&hour.raw, 24).is_none()
        {
            let mins = min.values();
            let hours = hour.values();
            if mins.len() * hours.len() <= 6 {
                let mut times = Vec::new();
                for h in &hours {
                    for m in &mins {
                        times.push(format!("{h:02}:{m:02}"));
                    }
                }
                let last = times.pop().unwrap();
                return if times.is_empty() {
                    format!("At {last}")
                } else {
                    format!("At {} and {last}", times.join(", "))
                };
            }
        }

        let mut out = String::new();
        if self.has_seconds && !sec_zero {
            out = if self.second.any {
                "Every second".into()
            } else if let Some(n) = every(&self.second.raw, 60) {
                format!("Every {n} seconds")
            } else {
                format!(
                    "At second {}",
                    join_values(&self.second.values(), |v| v.to_string())
                )
            };
        }

        let minute_text = if min.any {
            "every minute".to_string()
        } else if let Some(n) = every(&min.raw, 60) {
            plural(n, "minute")
        } else if let Some(m) = single(min) {
            let hour_window = {
                let h = hour.values();
                h.len() > 1 && h.windows(2).all(|w| w[1] == w[0] + 1) && every(&hour.raw, 24).is_none()
            };
            if (hour.any || hour_window) && m == 0 {
                "at the start of every hour".to_string()
            } else if hour_window {
                format!("at {m} minutes past every hour")
            } else if hour.any && m == 0 {
                "at the start of every hour".to_string()
            } else if hour.any {
                format!("at {m} minutes past every hour")
            } else if let Some(n) = every(&hour.raw, 24).filter(|_| out.is_empty()) {
                // Only without seconds: this shorter wording would drop them.
                let tail = if n == 1 {
                    "every hour".to_string()
                } else {
                    format!("every {n} hours")
                };
                return format!("At :{m:02}, {tail}");
            } else {
                format!("at minute {m}")
            }
        } else {
            format!("at minutes {}", join_values(&min.values(), |v| v.to_string()))
        };

        if out.is_empty() {
            out = capitalize(&minute_text);
        } else if !min.any {
            out.push_str(&format!(", {minute_text}"));
        }

        if !hour.any {
            let hours = hour.values();
            let text = if let Some(n) = every(&hour.raw, 24) {
                plural(n, "hour")
            } else if hours.len() > 1 && hours.windows(2).all(|w| w[1] == w[0] + 1) {
                format!("between {:02}:00 and {:02}:59", hours[0], hours[hours.len() - 1])
            } else {
                format!("during hour {}", join_values(&hours, |h| format!("{h:02}:00")))
            };
            out.push_str(&format!(", {text}"));
        }
        out
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
