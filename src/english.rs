//! Plain English to cron: "every weekday at 9am" becomes `0 9 * * mon-fri`.

use crate::schedule::{ParseError, Schedule};

const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

fn err(message: impl Into<String>) -> ParseError {
    ParseError {
        field: "english",
        message: message.into(),
    }
}

fn day_index(word: &str) -> Option<u32> {
    let w = word.trim_end_matches('s');
    if w.len() < 3 {
        return None;
    }
    let full = [
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ];
    DAYS.iter()
        .zip(full)
        .position(|(short, long)| {
            w == *short
                || long.starts_with(w)
                || w == "tues" && *short == "tue"
                || w == "thur" && *short == "thu"
        })
        .map(|i| i as u32)
}

fn month_index(word: &str) -> Option<u32> {
    if word.len() < 3 {
        return None;
    }
    let full = [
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
    ];
    MONTHS
        .iter()
        .zip(full)
        .position(|(short, long)| word == *short || long.starts_with(word))
        .map(|i| i as u32 + 1)
}

/// "mon-fri" and "9am-5pm" are read as "mon to fri" and "9am to 5pm".
fn spell_out_range(word: &str) -> Vec<&str> {
    if let Some((a, b)) = word.split_once('-') {
        let days = day_index(a).is_some() && day_index(b).is_some();
        let months = month_index(a).is_some() && month_index(b).is_some();
        let times = time(a, None).is_some() && time(b, None).is_some();
        if days || months || times {
            return vec![a, "to", b];
        }
    }
    vec![word]
}

fn ordinal(word: &str) -> Option<u32> {
    let words = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    ];
    if let Some(i) = words.iter().position(|w| *w == word) {
        return Some(i as u32 + 1);
    }
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &word[digits.len()..];
    if !digits.is_empty() && ["", "st", "nd", "rd", "th"].contains(&suffix) {
        return digits.parse().ok().filter(|d| (1..=31).contains(d));
    }
    None
}

/// Parses "9", "9am", "9:30", "9:30pm", "17:00", "noon", "midnight".
/// `next` lets "9 am" (two words) work too; the bool says whether it was used.
fn time(word: &str, next: Option<&str>) -> Option<((u32, u32), bool)> {
    match word {
        "noon" | "midday" => return Some(((12, 0), false)),
        "midnight" => return Some(((0, 0), false)),
        _ => {}
    }
    let (body, mut meridiem, used_next) = if let Some(b) = word.strip_suffix("am") {
        (b, Some(false), false)
    } else if let Some(b) = word.strip_suffix("pm") {
        (b, Some(true), false)
    } else if matches!(next, Some("am") | Some("pm")) {
        (word, Some(next == Some("pm")), true)
    } else {
        (word, None, false)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None => (body.parse::<u32>().ok()?, 0),
    };
    if m > 59 {
        return None;
    }
    let h = match meridiem.take() {
        Some(pm) => {
            if !(1..=12).contains(&h) {
                return None;
            }
            (h % 12) + if pm { 12 } else { 0 }
        }
        None if body.contains(':') && h <= 23 => h,
        None => return None, // a bare number isn't a time ("every 5 minutes")
    };
    Some(((h, m), used_next))
}

fn unit(word: &str) -> Option<&'static str> {
    match word.trim_end_matches('s') {
        "second" | "sec" => Some("second"),
        "minute" | "min" => Some("minute"),
        "hour" | "hr" => Some("hour"),
        "day" => Some("day"),
        _ => None,
    }
}

fn list(values: &[u32]) -> String {
    values.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

fn dow_field(days: &[u32]) -> String {
    let mut d = days.to_vec();
    d.sort_unstable();
    d.dedup();
    if d == [1, 2, 3, 4, 5] {
        return "mon-fri".into();
    }
    if d.len() >= 3 && d.windows(2).all(|w| w[1] == w[0] + 1) {
        return format!("{}-{}", DAYS[d[0] as usize], DAYS[d[d.len() - 1] as usize]);
    }
    d.iter().map(|i| DAYS[*i as usize]).collect::<Vec<_>>().join(",")
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Said {
    Time,
    Weekday,
    Date,
    Month,
    EveryDay,
}

/// Cron combines every time with every day, so "mondays at 9am and fridays at 5pm"
/// would also run at 5pm on mondays. True when two kinds of word take turns
/// (day, time, day, time) and both change from one turn to the next.
fn paired(said: &[(Said, u32)], first: &[Said], second: &[Said]) -> bool {
    let mut turns: Vec<(bool, Vec<(Said, u32)>)> = Vec::new();
    for &(kind, value) in said {
        let is_first = first.contains(&kind);
        if !is_first && !second.contains(&kind) {
            continue;
        }
        match turns.last_mut() {
            Some((same, values)) if *same == is_first => values.push((kind, value)),
            _ => turns.push((is_first, vec![(kind, value)])),
        }
    }
    for (_, values) in &mut turns {
        values.sort_unstable();
        values.dedup();
    }
    let changes = |side: bool| {
        let mut own = turns.iter().filter(|t| t.0 == side).map(|t| &t.1);
        let start = own.next();
        own.any(|values| Some(values) != start)
    };
    turns.len() >= 4 && changes(true) && changes(false)
}

#[derive(Default)]
struct Spec {
    /// Times and days in the order they were written.
    said: Vec<(Said, u32)>,
    second: Option<String>,
    minute: Option<String>,
    hour: Option<String>,
    hour_step: Option<u32>,
    uneven_hours: bool,
    hour_range: Option<(u32, u32)>,
    cuts_an_hour: bool,
    ends_mid_hour: bool,
    dom: Option<String>,
    month: Option<String>,
    dow: Vec<u32>,
    times: Vec<(u32, u32)>,
    any_day: bool,
    weekly: bool,
    monthly: bool,
    yearly: bool,
}

impl Schedule {
    /// Builds a schedule from plain English.
    ///
    /// Understands phrases such as "every 15 minutes", "every weekday at 9am",
    /// "monday through thursday at 8am",
    /// "at 9:30 and 17:30 on mondays and fridays", "every 2 hours between 9am and 5pm",
    /// "on the 1st and 15th at noon", "on the last day of the month at 18:00",
    /// "every year on march 3rd", "hourly", "daily", "weekly" and "monthly".
    ///
    /// ```
    /// use atlas_cron::Schedule;
    /// let s = Schedule::from_english("every weekday at 9am").unwrap();
    /// assert_eq!(s.as_str(), "0 9 * * mon-fri");
    /// ```
    pub fn from_english(text: &str) -> Result<Schedule, ParseError> {
        let lower: Vec<char> = text
            .to_lowercase()
            .replace("a.m.", "am")
            .replace("p.m.", "pm")
            .chars()
            .collect();
        let digit = |i: usize| lower.get(i).is_some_and(char::is_ascii_digit);
        let cleaned: String = lower
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                if c.is_alphanumeric() || c == ':' || c == '-' {
                    c
                } else if c == '.' && i > 0 && digit(i - 1) && digit(i + 1) {
                    // "17.30" is a time, as it is written in much of Europe.
                    ':'
                } else {
                    ' '
                }
            })
            .collect();
        let mut words: Vec<&str> = cleaned
            .split_whitespace()
            .flat_map(spell_out_range)
            .filter(|w| {
                !matches!(
                    *w,
                    "run" | "runs" | "it" | "of" | "the" | "a" | "o" | "clock" | "oclock" | "s"
                )
            })
            .collect();
        // "every half hour", "every quarter of an hour"
        let mut at = 0;
        while at < words.len() {
            let rest = &words[at..];
            let found = match rest {
                ["half", "hour" | "an", ..] if rest.get(1) == Some(&"hour") => Some(("30", 2)),
                ["half", "an", "hour", ..] => Some(("30", 3)),
                ["quarter", "hour", ..] => Some(("15", 2)),
                ["quarter", "an", "hour", ..] => Some(("15", 3)),
                _ => None,
            };
            if let Some((minutes, used)) = found {
                words.splice(at..at + used, [minutes, "minutes"]);
            }
            at += 1;
        }
        // "every evening at 7" means 19:00.
        let part = words
            .iter()
            .position(|w| matches!(*w, "morning" | "mornings" | "evening" | "evenings"));
        let told: Vec<String>;
        if let Some(position) = part {
            let evening = words.remove(position).starts_with("evening");
            let mut found = false;
            let mut twelve = false;
            told = words
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    let hour = w.split(':').next().and_then(|h| h.parse::<u32>().ok());
                    let after_at = i > 0 && words[i - 1] == "at";
                    match hour {
                        Some(12) if after_at => {
                            twelve = true;
                            (*w).to_string()
                        }
                        Some(1..=11) if after_at => {
                            found = true;
                            format!("{w}{}", if evening { "pm" } else { "am" })
                        }
                        _ => (*w).to_string(),
                    }
                })
                .collect();
            if twelve {
                // Neither "am" nor "pm" is what people reliably mean here.
                return Err(err("12 is unclear here: write \"noon\" or \"midnight\""));
            }
            if !found {
                return Err(err("say the time too, such as \"every morning at 7\""));
            }
            words = told.iter().map(String::as_str).collect();
        }
        // "hourly at 15 past", "every hour at 30 past the hour"
        let mut past = None;
        if let Some(position) = words.iter().position(|w| *w == "past") {
            let minute = position
                .checked_sub(1)
                .and_then(|p| words[p].parse::<u32>().ok())
                .filter(|m| *m < 60);
            let hourly = words.contains(&"hourly") || words.windows(2).any(|w| w == ["every", "hour"]);
            let (Some(minute), true) = (minute, hourly) else {
                return Err(err("write it as \"every hour at 15 past\""));
            };
            let from = if position >= 2 && words[position - 2] == "at" {
                position - 2
            } else {
                position - 1
            };
            let to = if words.get(position + 1..position + 2) == Some(&["hour"]) {
                position + 2
            } else {
                position + 1
            };
            words.drain(from..to);
            past = Some(minute);
        }
        if words.is_empty() {
            return Err(err(
                "describe when it should run, for example \"every weekday at 9am\"",
            ));
        }

        // "first monday" and "friday 13th" need both to match, but cron runs on either.
        let day = |w: &str| day_index(w).is_some();
        for pair in words.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let nth = |w: &str| w == "last" || ordinal(w).is_some() && !w.bytes().all(|c| c.is_ascii_digit());
            if nth(a) && day(b) || day(a) && nth(b) {
                return Err(err(format!(
                    "cron can't express \"{a} {b}\": it would run on every matching weekday and every matching date"
                )));
            }
        }

        // "monthly on friday" means once a month, but cron would run every Friday.
        for (i, w) in words.iter().enumerate() {
            if !matches!(*w, "month" | "months" | "monthly") {
                continue;
            }
            let after = &words[i + 1..];
            let after = after.strip_prefix(&["on"]).unwrap_or(after);
            if let Some(d) = after.first().filter(|d| day(d) && !d.ends_with('s')) {
                return Err(err(format!(
                    "cron can't run once a month on a {d}: write \"every {d}\" for each week, or \"on the 1st\" for once a month"
                )));
            }
        }

        // The same request with a word between: "friday on the 13th".
        for w in words.windows(3) {
            let date = |x: &str| ordinal(x).is_some();
            if matches!(w[1], "on" | "in") && (day(w[0]) && date(w[2]) || date(w[0]) && day(w[2])) {
                return Err(err(format!(
                    "cron can't express \"{} {} {}\": it would run on every matching weekday and every matching date",
                    w[0], w[1], w[2]
                )));
            }
        }

        // "every weekday on the 1st" means both, but cron would run on either.
        // Only an "and" between the two asks for either.
        let weekday = |w: &str| {
            day(w)
                || matches!(
                    w,
                    "weekday" | "weekdays" | "workday" | "workdays" | "weekend" | "weekends"
                )
        };
        let date = |w: &str| w == "last" || ordinal(w).is_some() && !w.bytes().all(|c| c.is_ascii_digit());
        let asks_for_either = words.iter().enumerate().any(|(i, w)| {
            let Some(&before) = i.checked_sub(1).and_then(|p| words.get(p)) else {
                return false;
            };
            let after = words[i + 1..]
                .iter()
                .find(|w| !matches!(**w, "on" | "in" | "every" | "each"));
            let month = month_index(before).is_some() || before.starts_with("month");
            *w == "and"
                && after.is_some_and(|&after| {
                    weekday(before) && date(after) || (date(before) || month) && weekday(after)
                })
        });
        if words.iter().any(|w| weekday(w)) && words.iter().any(|w| date(w)) && !asks_for_either {
            return Err(err(
                "cron can't express a weekday and a date together: it would run on every matching weekday and every matching date (to get either, join them with \"and\")",
            ));
        }

        let mut s = Spec::default();
        // Where the last interval ("every …") was, to spot a second one.
        let mut interval_at = None;
        let mut i = 0;
        while i < words.len() {
            let w = words[i];
            let next = words.get(i + 1).copied();

            // Times: "9am", "9:30", "noon", "5 pm"
            if let Some((t, used)) = time(w, next) {
                if words.get(i + 1 + used as usize) == Some(&"to") {
                    return Err(err(
                        "write a window as \"between 9am and 5pm\" or \"from 9am to 5pm\"",
                    ));
                }
                s.times.push(t);
                s.said.push((Said::Time, t.0 * 60 + t.1));
                i += 1 + used as usize;
                continue;
            }

            match w {
                "at" | "and" | "on" | "in" | "every" | "each" | "day" | "days" | "month" | "monthly"
                | "daily" | "nightly" | "night" | "hourly" | "weekly" | "week" | "yearly" | "annually"
                | "year" | "minutely"
                    if {
                        let start = i;
                        let before = s.intervals();
                        let handled = handled_keyword(w, &words, &mut i, &mut s)?;
                        let after = s.intervals();
                        if before != after {
                            // Only one interval fits: a second one would replace the
                            // first, or merge with it into something else.
                            let replaced = before.iter().zip(&after).any(|(a, b)| a.is_some() && a != b);
                            let joined = interval_at.is_some_and(|at| words[at..start].contains(&"and"));
                            if replaced || joined {
                                return Err(two_schedules("two different intervals"));
                            }
                            interval_at = Some(start);
                        }
                        if matches!(w, "day" | "days" | "daily" | "nightly" | "night") {
                            s.said.push((Said::EveryDay, 0));
                        }
                        handled
                    } => {}
                // "from monday through friday" names days, not a time window.
                "from" if next.is_some_and(|x| day_index(x).is_some()) => i += 1,
                "between" | "from" => {
                    let (a, used_a) = words
                        .get(i + 1)
                        .and_then(|x| time(x, words.get(i + 2).copied()))
                        .ok_or_else(|| err(format!("`{w}` needs two times, like \"between 9am and 5pm\"")))?;
                    let j = i + 2 + used_a as usize;
                    if !matches!(
                        words.get(j).copied(),
                        Some("and") | Some("to") | Some("until") | Some("till")
                    ) {
                        return Err(err(format!(
                            "`{w}` needs two times, like \"between 9am and 5pm\""
                        )));
                    }
                    let (b, used_b) = words
                        .get(j + 1)
                        .and_then(|x| time(x, words.get(j + 2).copied()))
                        .ok_or_else(|| err("missing the end time, like \"between 9am and 5pm\""))?;
                    // The window ends before the end hour unless it ends on a minute past it.
                    let end = if b.1 == 0 {
                        b.0.checked_sub(1).unwrap_or(23)
                    } else {
                        b.0
                    };
                    if end < a.0 {
                        return Err(err("the window has to end later the same day"));
                    }
                    // Cron can't open or close a window partway through an hour.
                    // Once-an-hour schedules may still end at, say, 5:30pm.
                    s.cuts_an_hour |= a.1 != 0;
                    s.ends_mid_hour |= b.1 != 0 && b.1 != 59;
                    if s.hour_range.is_some_and(|first| first != (a.0, end)) {
                        return Err(two_schedules("two different time windows"));
                    }
                    s.hour_range = Some((a.0, end));
                    i = j + 2 + used_b as usize;
                }
                "quarterly" => {
                    if s.month.is_some() {
                        return Err(two_month_choices());
                    }
                    s.month = Some("*/3".into());
                    s.monthly = true;
                    i += 1;
                }
                "weekday" | "weekdays" | "workday" | "workdays" => {
                    s.dow.extend([1, 2, 3, 4, 5]);
                    s.said.extend([1, 2, 3, 4, 5].map(|d| (Said::Weekday, d)));
                    i += 1;
                }
                "weekend" | "weekends" => {
                    s.dow.extend([0, 6]);
                    s.said.extend([0, 6].map(|d| (Said::Weekday, d)));
                    i += 1;
                }
                "last" => {
                    if matches!(next, Some("day")) {
                        s.dom = Some(match s.dom.take() {
                            Some(dates) => format!("{dates},L"),
                            None => "L".into(),
                        });
                        s.said.push((Said::Date, 32));
                        i += 2;
                    } else {
                        return Err(err("only \"last day of the month\" is supported for `last`"));
                    }
                }
                _ => {
                    if let Some(d) = day_index(w) {
                        // "monday through friday", "sat to mon"
                        let end = matches!(next, Some("through" | "thru" | "to" | "until"))
                            .then(|| words.get(i + 2).and_then(|x| day_index(x)))
                            .flatten();
                        if let Some(end) = end {
                            let span = (end + 7 - d) % 7;
                            s.dow.extend((0..=span).map(|n| (d + n) % 7));
                            s.said.extend((0..=span).map(|n| (Said::Weekday, (d + n) % 7)));
                            i += 3;
                        } else {
                            s.dow.push(d);
                            s.said.push((Said::Weekday, d));
                            i += 1;
                        }
                    } else if let Some(m) = month_index(w) {
                        // "january through march", "nov to feb"
                        let end = matches!(next, Some("through" | "thru" | "to" | "until"))
                            .then(|| words.get(i + 2).and_then(|x| month_index(x)))
                            .flatten();
                        if let Some(end) = end {
                            for n in 0..=(end + 12 - m) % 12 {
                                s.month = Some(merge(s.month.take(), (m - 1 + n) % 12 + 1));
                                s.said.push((Said::Month, (m - 1 + n) % 12 + 1));
                            }
                            i += 3;
                            continue;
                        }
                        let day = next.and_then(ordinal);
                        s.month = Some(merge(s.month.take(), m));
                        s.said.push((Said::Month, m));
                        if let Some(d) = day {
                            s.said.push((Said::Date, d));
                            s.dom = Some(merge(s.dom.take(), d));
                            i += 2;
                        } else {
                            i += 1;
                        }
                    } else if let Some(d) = ordinal(w) {
                        // "at 9" must not quietly become the 9th of the month.
                        let bare = w.bytes().all(|b| b.is_ascii_digit());
                        let after_on = i > 0 && matches!(words[i - 1], "on" | "day" | "days");
                        // "on the 1st at 8" must not add the 8th either.
                        let after_at = i > 0 && words[i - 1] == "at";
                        if bare && !after_on && (s.dom.is_none() || after_at) {
                            return Err(err(format!(
                                "`{w}` could be a time or a day: write \"{w}am\" or \"{w}:00\" for a time, or \"on {w}\" for a day"
                            )));
                        }
                        s.dom = Some(merge(s.dom.take(), d));
                        s.said.push((Said::Date, d));
                        i += 1;
                    } else {
                        return Err(err(format!("didn't understand `{w}`")));
                    }
                }
            }
        }

        if s.month
            .as_deref()
            .is_some_and(|m| m.starts_with('*') && m.contains(','))
        {
            return Err(two_month_choices());
        }
        use Said::{Date, EveryDay, Month, Time, Weekday};
        if paired(&s.said, &[Time], &[Weekday, Date, Month, EveryDay]) {
            return Err(two_schedules("different times for different days"));
        }
        if paired(&s.said, &[Month], &[Date, Weekday]) {
            return Err(two_schedules("different days for different months"));
        }

        if let Some(minute) = past {
            s.minute = Some(minute.to_string());
        }
        build(s)
    }
}

impl Spec {
    /// The seconds, minutes, hours and days steps asked for so far.
    fn intervals(&self) -> [Option<String>; 4] {
        [
            self.second.clone(),
            self.minute.clone(),
            self.hour_step.map(|n| n.to_string()),
            self.dom.clone().filter(|d| d.starts_with('*')),
        ]
    }
}

fn two_schedules(what: &str) -> ParseError {
    err(format!(
        "cron can't hold {what} in one schedule; use two schedules"
    ))
}

fn merge(existing: Option<String>, v: u32) -> String {
    match existing {
        Some(e) if e.split(',').any(|x| x == v.to_string()) => e,
        Some(e) => format!("{e},{v}"),
        None => v.to_string(),
    }
}

fn two_month_choices() -> ParseError {
    err("\"quarterly\" and \"every N months\" already choose the months")
}

fn uneven_interval(n: u32, unit: &str) -> ParseError {
    err(format!(
        "every {n} {unit}s doesn't divide evenly, so cron would leave a shorter gap; pick a number that does"
    ))
}

/// Handles "every …", "hourly", "daily" and friends. Returns false for a plain filler word.
fn handled_keyword(w: &str, words: &[&str], i: &mut usize, s: &mut Spec) -> Result<bool, ParseError> {
    let next = words.get(*i + 1).copied();
    match w {
        "at" | "and" | "on" | "in" => *i += 1,
        "every" | "each" => {
            // "every 15 minutes", "every 2 hours", "every minute", "every day", "every monday"
            if let Some(n) = next.and_then(|x| x.parse::<u32>().ok()) {
                // "every 3 months": the months restart in January, so only
                // numbers that divide the year keep an even gap.
                if matches!(words.get(*i + 2), Some(&("month" | "months"))) {
                    match n {
                        0 => return Err(err("the interval can't be 0")),
                        1 => {}
                        2 | 3 | 4 | 6 => {
                            if s.month.is_some() {
                                return Err(two_month_choices());
                            }
                            s.month = Some(format!("*/{n}"));
                        }
                        5 | 7..=11 => return Err(uneven_interval(n, "month")),
                        _ => {
                            return Err(err(format!(
                                "every {n} months doesn't fit cron; use a smaller interval"
                            )))
                        }
                    }
                    s.monthly = true;
                    *i += 3;
                    return Ok(true);
                }
                let u = words.get(*i + 2).and_then(|x| unit(x)).ok_or_else(|| {
                    err(format!(
                        "\"every {n}\" needs a unit: seconds, minutes, hours, days or months"
                    ))
                })?;
                if n == 0 {
                    return Err(err("the interval can't be 0"));
                }
                // "*/45" runs at :00 and :45, which is not every 45 minutes.
                let size = if u == "day" {
                    0
                } else if u == "hour" {
                    24
                } else {
                    60
                };
                let uneven = size > 0 && n < size && size % n != 0;
                if uneven && u != "hour" {
                    return Err(uneven_interval(n, u));
                }
                if uneven {
                    s.uneven_hours = true;
                }
                match u {
                    "second" if n < 60 => s.second = Some(format!("*/{n}")),
                    "minute" if n < 60 => s.minute = Some(format!("*/{n}")),
                    "hour" if n < 24 => s.hour_step = Some(n),
                    "day" if n < 32 => s.dom = Some(format!("*/{n}")),
                    _ => {
                        return Err(err(format!(
                            "every {n} {u}s doesn't fit cron; use a smaller interval"
                        )))
                    }
                }
                *i += 3;
            } else {
                match next.and_then(unit) {
                    Some("second") => s.second = Some("*".into()),
                    Some("minute") => s.minute = Some("*".into()),
                    Some("hour") => s.hour_step = Some(1),
                    Some("day") => s.any_day = true,
                    _ => {
                        // "every monday", "every weekday", "every month", "every week"
                        *i += 1;
                        return Ok(true);
                    }
                }
                *i += 2;
            }
        }
        "minutely" => {
            s.minute = Some("*".into());
            *i += 1;
        }
        "hourly" => {
            s.hour_step = Some(1);
            *i += 1;
        }
        "day" | "days" | "daily" | "nightly" | "night" => {
            s.any_day = true;
            *i += 1;
        }
        // Defaults for these are filled in at the end, so "every year on march 3rd" works.
        "week" | "weekly" => {
            s.weekly = true;
            *i += 1;
        }
        "month" | "monthly" => {
            s.monthly = true;
            *i += 1;
        }
        "year" | "yearly" | "annually" => {
            s.yearly = true;
            *i += 1;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn build(mut s: Spec) -> Result<Schedule, ParseError> {
    if s.dom
        .as_deref()
        .is_some_and(|d| d.contains('*') && d.contains(','))
    {
        return Err(err(
            "cron can't mix \"every N days\" with a date: use one of them",
        ));
    }
    // Cron runs on either a date or a weekday, so these would run far too often.
    if s.weekly && s.dow.is_empty() && s.dom.is_some() {
        return Err(err(
            "a weekly schedule runs on a weekday, not a date: write \"every monday\" or \"every month on the 1st\"",
        ));
    }
    if s.yearly && !s.dow.is_empty() && (s.month.is_none() || s.dom.is_some()) {
        return Err(err(
            "cron can't run once a year on a weekday: give a date, like \"every year on march 3rd\"",
        ));
    }
    // "every year on fridays in march" already says which days: all of them.
    if s.yearly && s.dow.is_empty() {
        s.month.get_or_insert_with(|| "1".into());
        s.dom.get_or_insert_with(|| "1".into());
    }
    if s.monthly && s.dom.is_none() && s.dow.is_empty() {
        s.dom = Some("1".into());
    }
    if s.weekly && s.dow.is_empty() {
        s.dow.push(0);
    }
    let has_day = s.dom.is_some() || s.month.is_some() || !s.dow.is_empty() || s.any_day || s.monthly;
    let has_interval = s.second.is_some() || s.minute.is_some() || s.hour_step.is_some();
    if !has_day && !has_interval && s.times.is_empty() && s.hour_range.is_none() {
        return Err(err(
            "couldn't find a time or an interval, try \"every day at 9am\"",
        ));
    }

    if s.cuts_an_hour || s.ends_mid_hour && (s.second.is_some() || s.minute.is_some()) {
        return Err(err(
            "cron can't start or stop partway through an hour, try \"between 9am and 5pm\"",
        ));
    }

    // Inside a window the steps simply start at its first hour, so that's fine.
    if let (true, None, Some(n)) = (s.uneven_hours, s.hour_range, s.hour_step) {
        return Err(uneven_interval(n, "hour"));
    }

    // Clock times: they must share one minute, since cron can't pair hours with minutes.
    if !s.times.is_empty() {
        if has_interval {
            // "every 15 minutes at 9am" → every 15 minutes during the 9 o'clock hour
            let (hour, minute) = s.times[0];
            if s.times.len() > 1 || minute != 0 || s.hour_step.is_some() || s.hour_range.is_some() {
                return Err(err("mix either clock times or an interval, not both"));
            }
            s.hour = Some(hour.to_string());
        } else {
            let minutes: Vec<u32> = s.times.iter().map(|t| t.1).collect();
            if minutes.iter().any(|m| *m != minutes[0]) {
                return Err(err(
                    "cron can't run at times with different minutes (like 9:00 and 17:30) in one schedule; use two schedules",
                ));
            }
            let mut hours: Vec<u32> = s.times.iter().map(|t| t.0).collect();
            hours.sort_unstable();
            hours.dedup();
            s.minute = Some(minutes[0].to_string());
            s.hour = Some(list(&hours));
        }
    }

    let hour = match (s.hour.take(), s.hour_range, s.hour_step) {
        (Some(h), _, _) => h,
        (None, Some((a, b)), Some(n)) if n > 1 => format!("{a}-{b}/{n}"),
        (None, Some((a, b)), _) => format!("{a}-{b}"),
        (None, None, Some(n)) if n > 1 => format!("*/{n}"),
        (None, None, Some(_)) => "*".into(),
        // A day with no time defaults to midnight; a window or interval to every hour.
        (None, None, None) if s.minute.is_none() && s.second.is_none() => "0".into(),
        (None, None, None) => "*".into(),
    };
    let minute = s.minute.unwrap_or_else(|| {
        if s.second.is_some() {
            "*".into()
        } else {
            "0".into()
        }
    });
    let dow = if s.dow.is_empty() {
        "*".into()
    } else {
        dow_field(&s.dow)
    };
    let expr = format!(
        "{}{minute} {hour} {} {} {dow}",
        s.second.map(|x| format!("{x} ")).unwrap_or_default(),
        s.dom.unwrap_or_else(|| "*".into()),
        s.month.unwrap_or_else(|| "*".into()),
    );
    Schedule::parse(&expr)
}

#[cfg(test)]
mod parts_of_an_hour {
    use crate::Schedule;

    fn cron(text: &str) -> Option<String> {
        Schedule::from_english(text).ok().map(|s| s.to_string())
    }

    #[test]
    fn it_is_understood() {
        assert_eq!(
            cron("every half hour").as_deref(),
            Some("*/30 * * * *"),
            "every half hour"
        );
        assert_eq!(
            cron("every quarter of an hour").as_deref(),
            Some("*/15 * * * *"),
            "every quarter of an hour"
        );
        assert_eq!(
            cron("every quarter hour on weekdays").as_deref(),
            Some("*/15 * * * mon-fri"),
            "every quarter hour on weekdays"
        );
        assert_eq!(cron("half past"), None, "half past");
    }
}

#[cfg(test)]
mod parts_of_a_day {
    use crate::Schedule;

    fn cron(text: &str) -> Option<String> {
        Schedule::from_english(text).ok().map(|s| s.to_string())
    }

    #[test]
    fn it_is_understood() {
        assert_eq!(
            cron("every morning at 7").as_deref(),
            Some("0 7 * * *"),
            "every morning at 7"
        );
        assert_eq!(
            cron("every evening at 7:30").as_deref(),
            Some("30 19 * * *"),
            "every evening at 7:30"
        );
        assert_eq!(
            cron("weekday mornings at 9").as_deref(),
            Some("0 9 * * mon-fri"),
            "weekday mornings at 9"
        );
        assert_eq!(cron("every morning"), None, "every morning");
        assert_eq!(cron("every evening at 12"), None, "every evening at 12");
        assert_eq!(cron("every morning at 12:30"), None, "every morning at 12:30");
        assert_eq!(
            cron("every evening at 9am and 5pm"),
            None,
            "every evening at 9am and 5pm"
        );
    }
}

#[cfg(test)]
mod minutes_past {
    use crate::Schedule;

    fn cron(text: &str) -> Option<String> {
        Schedule::from_english(text).ok().map(|s| s.to_string())
    }

    #[test]
    fn it_is_understood() {
        assert_eq!(
            cron("hourly at 15 past").as_deref(),
            Some("15 * * * *"),
            "hourly at 15 past"
        );
        assert_eq!(
            cron("every hour at 30 past the hour on weekdays").as_deref(),
            Some("30 * * * mon-fri"),
            "every hour at 30 past the hour on weekdays"
        );
        assert_eq!(cron("every day at 15 past"), None, "every day at 15 past");
        assert_eq!(cron("hourly at 75 past"), None, "hourly at 75 past");
    }
}

#[cfg(test)]
mod quarters {
    use crate::Schedule;

    fn cron(text: &str) -> Option<String> {
        Schedule::from_english(text).ok().map(|s| s.to_string())
    }

    #[test]
    fn it_is_understood() {
        assert_eq!(cron("quarterly").as_deref(), Some("0 0 1 */3 *"), "quarterly");
        assert_eq!(
            cron("quarterly on the 15th at 9am").as_deref(),
            Some("0 9 15 */3 *"),
            "quarterly on the 15th at 9am"
        );
        assert_eq!(cron("quarterly in march"), None, "quarterly in march");
    }
}

#[cfg(test)]
mod every_few_months {
    use crate::Schedule;

    fn cron(text: &str) -> Option<String> {
        Schedule::from_english(text).ok().map(|s| s.to_string())
    }

    #[test]
    fn it_is_understood() {
        assert_eq!(cron("every 3 months").as_deref(), Some("0 0 1 */3 *"));
        assert_eq!(
            cron("every 2 months on the 15th at 9am").as_deref(),
            Some("0 9 15 */2 *")
        );
        assert_eq!(cron("every 6 months").as_deref(), Some("0 0 1 */6 *"));
        assert_eq!(cron("every 1 month").as_deref(), Some("0 0 1 * *"));
        for refused in [
            "every 5 months",
            "every 12 months",
            "every 0 months",
            "every 3 months in march",
            "every 3 months on friday",
            "quarterly every 2 months",
        ] {
            assert_eq!(cron(refused), None, "{refused}");
        }
    }
}
