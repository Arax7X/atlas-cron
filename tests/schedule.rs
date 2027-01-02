use atlas_cron::{CronFile, Fired, Schedule, Scheduler};
use chrono::{DateTime, TimeZone, Utc};
use chrono_tz::America::New_York;
use chrono_tz::Europe::Amsterdam;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, mo, d, h, mi, s).unwrap()
}

fn next_n(expr: &str, from: DateTime<Utc>, n: usize) -> Vec<String> {
    let s: Schedule = expr.parse().unwrap();
    s.upcoming(&from)
        .take(n)
        .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
        .collect()
}

#[test]
fn every_minute() {
    assert_eq!(
        next_n("* * * * *", utc(2026, 1, 1, 0, 0, 30), 3),
        [
            "2026-01-01 00:01:00",
            "2026-01-01 00:02:00",
            "2026-01-01 00:03:00"
        ]
    );
}

#[test]
fn strictly_after_the_given_time() {
    assert_eq!(
        next_n("0 9 * * *", utc(2026, 1, 1, 9, 0, 0), 1),
        ["2026-01-02 09:00:00"]
    );
}

#[test]
fn steps_ranges_and_lists() {
    assert_eq!(
        next_n("*/20 9-10 * * *", utc(2026, 1, 1, 10, 30, 0), 3),
        [
            "2026-01-01 10:40:00",
            "2026-01-02 09:00:00",
            "2026-01-02 09:20:00"
        ]
    );
    assert_eq!(next_n("5/15 * * * *", utc(2026, 1, 1, 0, 0, 0), 4).len(), 4);
    assert_eq!(
        next_n("5/15 * * * *", utc(2026, 1, 1, 0, 0, 0), 4),
        [
            "2026-01-01 00:05:00",
            "2026-01-01 00:20:00",
            "2026-01-01 00:35:00",
            "2026-01-01 00:50:00"
        ]
    );
    assert_eq!(
        next_n("0 0 1,15 * *", utc(2026, 1, 2, 0, 0, 0), 2),
        ["2026-01-15 00:00:00", "2026-02-01 00:00:00"]
    );
}

#[test]
fn weekday_names_and_weekends() {
    // 2026-12-18 is a Friday.
    assert_eq!(
        next_n("0 9 * * mon-fri", utc(2026, 12, 18, 10, 0, 0), 2),
        ["2026-12-21 09:00:00", "2026-12-22 09:00:00"]
    );
    assert_eq!(
        next_n("0 9 * * sat,sun", utc(2026, 12, 18, 10, 0, 0), 2),
        ["2026-12-19 09:00:00", "2026-12-20 09:00:00"]
    );
    // 7 is also Sunday, and wrap-around ranges work.
    assert_eq!(
        next_n("0 9 * * 7", utc(2026, 12, 18, 10, 0, 0), 1),
        ["2026-12-20 09:00:00"]
    );
    assert_eq!(
        next_n("0 9 * * fri-mon", utc(2026, 12, 18, 10, 0, 0), 3),
        [
            "2026-12-19 09:00:00",
            "2026-12-20 09:00:00",
            "2026-12-21 09:00:00"
        ]
    );
}

#[test]
fn month_names() {
    assert_eq!(
        next_n("0 0 1 jun *", utc(2026, 12, 18, 0, 0, 0), 1),
        ["2027-06-01 00:00:00"]
    );
}

#[test]
fn day_of_month_or_day_of_week_when_both_set() {
    // Classic cron: the 13th OR any Friday.
    let runs = next_n("0 0 13 * fri", utc(2027, 1, 1, 0, 0, 0), 4);
    assert_eq!(
        runs,
        [
            "2027-01-08 00:00:00",
            "2027-01-13 00:00:00",
            "2027-01-15 00:00:00",
            "2027-01-22 00:00:00"
        ]
    );
}

#[test]
fn last_day_of_month_including_leap_years() {
    assert_eq!(
        next_n("0 0 L * *", utc(2028, 1, 15, 0, 0, 0), 3),
        [
            "2028-01-31 00:00:00",
            "2028-02-29 00:00:00",
            "2028-03-31 00:00:00"
        ]
    );
}

#[test]
fn leap_day_only_schedule() {
    assert_eq!(
        next_n("0 12 29 2 *", utc(2026, 3, 1, 0, 0, 0), 1),
        ["2028-02-29 12:00:00"]
    );
}

#[test]
fn impossible_schedule_never_runs() {
    let s: Schedule = "0 0 30 2 *".parse().unwrap();
    assert!(s.next_after(&utc(2026, 1, 1, 0, 0, 0)).is_none());
}

#[test]
fn seconds_field() {
    assert_eq!(
        next_n("*/20 * * * * *", utc(2026, 1, 1, 0, 0, 5), 3),
        [
            "2026-01-01 00:00:20",
            "2026-01-01 00:00:40",
            "2026-01-01 00:01:00"
        ]
    );
}

#[test]
fn macros() {
    assert_eq!(
        next_n("@daily", utc(2026, 1, 1, 5, 0, 0), 1),
        ["2026-01-02 00:00:00"]
    );
    assert_eq!(
        next_n("@hourly", utc(2026, 1, 1, 5, 10, 0), 1),
        ["2026-01-01 06:00:00"]
    );
    assert_eq!(
        next_n("@weekly", utc(2026, 12, 18, 0, 0, 0), 1),
        ["2026-12-20 00:00:00"]
    );
    assert_eq!(
        next_n("@monthly", utc(2026, 12, 18, 0, 0, 0), 1),
        ["2027-01-01 00:00:00"]
    );
    assert_eq!(
        next_n("@yearly", utc(2026, 12, 18, 0, 0, 0), 1),
        ["2027-01-01 00:00:00"]
    );
}

#[test]
fn year_boundary() {
    assert_eq!(
        next_n("59 23 31 12 *", utc(2026, 12, 31, 23, 59, 0), 1),
        ["2027-12-31 23:59:00"]
    );
}

#[test]
fn time_zone_offsets() {
    let s: Schedule = "0 9 * * *".parse().unwrap();
    let from = Amsterdam.with_ymd_and_hms(2026, 12, 18, 10, 0, 0).unwrap();
    assert_eq!(
        s.next_after(&from).unwrap().to_rfc3339(),
        "2026-12-19T09:00:00+01:00"
    );
    let summer = Amsterdam.with_ymd_and_hms(2026, 7, 1, 10, 0, 0).unwrap();
    assert_eq!(
        s.next_after(&summer).unwrap().to_rfc3339(),
        "2026-07-02T09:00:00+02:00"
    );
}

#[test]
fn spring_forward_gap_runs_right_after_the_jump() {
    // Amsterdam skips 02:00-02:59 on 2026-03-29.
    let s: Schedule = "30 2 * * *".parse().unwrap();
    let from = Amsterdam.with_ymd_and_hms(2026, 3, 28, 12, 0, 0).unwrap();
    let runs: Vec<String> = s.upcoming(&from).take(2).map(|t| t.to_rfc3339()).collect();
    assert_eq!(runs, ["2026-03-29T03:00:00+02:00", "2026-03-30T02:30:00+02:00"]);
}

#[test]
fn spring_forward_does_not_double_fire() {
    let s: Schedule = "*/30 * * * *".parse().unwrap();
    let from = Amsterdam.with_ymd_and_hms(2026, 3, 29, 1, 15, 0).unwrap();
    let runs: Vec<String> = s
        .upcoming(&from)
        .take(4)
        .map(|t| t.format("%H:%M%:z").to_string())
        .collect();
    assert_eq!(runs, ["01:30+01:00", "03:00+02:00", "03:30+02:00", "04:00+02:00"]);
}

#[test]
fn fall_back_repeated_hour_fires_once() {
    // Amsterdam repeats 02:00-02:59 on 2026-10-25.
    let s: Schedule = "30 2 * * *".parse().unwrap();
    let from = Amsterdam.with_ymd_and_hms(2026, 10, 24, 12, 0, 0).unwrap();
    let runs: Vec<String> = s.upcoming(&from).take(2).map(|t| t.to_rfc3339()).collect();
    assert_eq!(runs, ["2026-10-25T02:30:00+02:00", "2026-10-26T02:30:00+01:00"]);
}

#[test]
fn new_york_dst() {
    let s: Schedule = "0 2 * * *".parse().unwrap();
    let from = New_York.with_ymd_and_hms(2026, 3, 7, 12, 0, 0).unwrap();
    let runs: Vec<String> = s.upcoming(&from).take(2).map(|t| t.to_rfc3339()).collect();
    assert_eq!(runs, ["2026-03-08T03:00:00-04:00", "2026-03-09T02:00:00-04:00"]);
}

#[test]
fn matches() {
    let s: Schedule = "*/15 9-17 * * mon-fri".parse().unwrap();
    assert!(s.matches(&utc(2026, 12, 18, 9, 45, 0)));
    assert!(!s.matches(&utc(2026, 12, 19, 9, 45, 0))); // Saturday
    assert!(!s.matches(&utc(2026, 12, 18, 9, 46, 0)));
}

#[test]
fn parse_errors_name_the_field() {
    let cases = [
        ("61 * * * *", "minute"),
        ("* 24 * * *", "hour"),
        ("* * 0 * *", "day-of-month"),
        ("* * * 13 *", "month"),
        ("* * * * funday", "day-of-week"),
        ("*/0 * * * *", "minute"),
        ("* * * *", "expression"),
        ("@sometimes", "expression"),
        ("* * 20-10 * *", "day-of-month"),
    ];
    for (expr, field) in cases {
        let err = expr.parse::<Schedule>().unwrap_err();
        assert_eq!(err.field, field, "{expr}: {err}");
    }
}

#[test]
fn explanations() {
    let cases = [
        ("30 9 * * mon-fri", "At 09:30, Monday through Friday"),
        (
            "*/15 9-17 * * mon-fri",
            "Every 15 minutes, between 09:00 and 17:59, Monday through Friday",
        ),
        ("0 0 L * *", "At 00:00, on the last day of the month"),
        ("0 0 1,15 * *", "At 00:00, on the 1st and 15th of the month"),
        ("@hourly", "At the start of every hour"),
        ("15 * * * *", "At 15 minutes past every hour"),
        ("0 */2 * * *", "At :00, every 2 hours"),
        ("*/10 * * * * *", "Every 10 seconds"),
        ("0 9,17 * * *", "At 09:00 and 17:00"),
        ("0 0 13 * fri", "At 00:00, on the 13th of the month or on Friday"),
        (
            "0 6 1 jan,jul *",
            "At 06:00, on the 1st of the month, in January and July",
        ),
        ("* * * * *", "Every minute"),
        ("0 12 22 * *", "At 12:00, on the 22nd of the month"),
        ("*/45 * * * *", "At minutes 0 and 45"),
        ("0 */5 * * *", "At 00:00, 05:00, 10:00, 15:00 and 20:00"),
        ("*/40 * * * * *", "At second 0 and 40"),
    ];
    for (expr, text) in cases {
        assert_eq!(Schedule::parse(expr).unwrap().explain(), text, "{expr}");
    }
}

#[test]
fn display_round_trips() {
    for expr in ["*/5 * * * *", "0 9 * * mon-fri", "0 0 L * *", "*/10 * * * * *"] {
        let s: Schedule = expr.parse().unwrap();
        assert_eq!(s.to_string().parse::<Schedule>().unwrap(), s);
    }
}

#[test]
fn cron_file_parsing() {
    let text = "\
# nightly jobs
TZ=Europe/Amsterdam

*/5 * * * *   ./sync.sh --quiet
0 3 * * *     pg_dump app > backup.sql
@hourly       curl -fsS https://example.com/ping
";
    let file = CronFile::parse(text).unwrap();
    assert_eq!(file.timezone.as_deref(), Some("Europe/Amsterdam"));
    assert_eq!(file.entries.len(), 3);
    assert_eq!(file.entries[0].command, "./sync.sh --quiet");
    assert_eq!(file.entries[1].line, 5);
    assert_eq!(file.entries[2].schedule.as_str(), "0 * * * *");
}

#[test]
fn cron_file_reports_every_bad_line() {
    let errors = CronFile::parse("61 * * * * echo hi\n0 0 * * *\n* * * * * ok\n@nope x\n").unwrap_err();
    let lines: Vec<usize> = errors.iter().map(|e| e.line).collect();
    assert_eq!(lines, [1, 2, 4]);
}

#[test]
fn scheduler_runs_due_jobs_and_reschedules() {
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    let mut s = Scheduler::new(Utc);
    s.add("tick", "* * * * * *", move || {
        c.fetch_add(1, Ordering::SeqCst);
    })
    .unwrap();
    let due = s.next_due().unwrap();
    assert!(s.run_due(due - chrono::Duration::milliseconds(1)).is_empty());
    assert_eq!(s.run_due(due), vec![Fired::Started("tick".into())]);
    assert!(s.next_due().unwrap() > due);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[test]
fn scheduler_skips_overlapping_runs() {
    let mut s = Scheduler::new(Utc);
    s.add("slow", "* * * * * *", || {
        std::thread::sleep(std::time::Duration::from_millis(400))
    })
    .unwrap();
    let first = s.next_due().unwrap();
    assert_eq!(s.run_due(first), vec![Fired::Started("slow".into())]);
    let second = s.next_due().unwrap();
    assert_eq!(s.run_due(second), vec![Fired::SkippedOverlap("slow".into())]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let third = s.next_due().unwrap();
    assert_eq!(s.run_due(third), vec![Fired::Started("slow".into())]);
}

#[test]
fn scheduler_rejects_bad_expressions() {
    let mut s = Scheduler::new(Utc);
    assert!(s.add("bad", "nope", || {}).is_err());
    assert!(s.is_empty());
}

#[test]
fn english_to_cron() {
    let cases = [
        ("every minute", "* * * * *"),
        ("every 15 minutes", "*/15 * * * *"),
        ("every 10 seconds", "*/10 * * * * *"),
        ("hourly", "0 * * * *"),
        ("daily", "0 0 * * *"),
        ("at midnight", "0 0 * * *"),
        ("every day at 9:30pm", "30 21 * * *"),
        ("Every weekday at 9am.", "0 9 * * mon-fri"),
        ("at 9am and 5pm", "0 9,17 * * *"),
        ("every monday and friday at 8 am", "0 8 * * mon,fri"),
        ("weekends at 10am", "0 10 * * sun,sat"),
        ("every sunday at 5:30pm", "30 17 * * sun"),
        ("weekly on friday at 4pm", "0 16 * * fri"),
        ("every 2 hours between 9am and 5pm", "0 9-16/2 * * *"),
        (
            "every 15 minutes on weekdays between 9am and 5pm",
            "*/15 9-16 * * mon-fri",
        ),
        ("every hour between 9am and 5:30pm", "0 9-17 * * *"),
        ("on the 1st and 15th at noon", "0 12 1,15 * *"),
        ("on the last day of the month at 18:00", "0 18 L * *"),
        ("every month", "0 0 1 * *"),
        ("every month on the 15th at 9am", "0 9 15 * *"),
        ("every year on march 3rd", "0 0 3 3 *"),
        ("annually", "0 0 1 1 *"),
        ("in january and july on the first at 6am", "0 6 1 1,7 *"),
        ("every 3 days", "0 0 */3 * *"),
        ("run every tuesday at 07:15", "15 7 * * tue"),
        ("every monday through friday at 8am", "0 8 * * mon-fri"),
        ("tuesday to thursday at noon", "0 12 * * tue-thu"),
        ("saturday through monday at 6pm", "0 18 * * sun,mon,sat"),
    ];
    for (text, expected) in cases {
        let s = Schedule::from_english(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(s.as_str(), expected, "{text}");
        // Round trip: the expression parses to the same schedule and can be explained.
        assert_eq!(Schedule::parse(expected).unwrap(), s);
        assert!(!s.explain().is_empty());
    }
}

#[test]
fn english_errors_explain_the_problem() {
    let cases = [
        ("", "describe when"),
        ("sometime soon", "didn't understand `sometime`"),
        ("at 9:00 and 17:30", "different minutes"),
        ("every 90 minutes", "doesn't fit cron"),
        ("every 0 minutes", "can't be 0"),
        ("between 5pm and 9am", "end later the same day"),
        ("every 5", "needs a unit"),
        ("at 13pm", "didn't understand"),
    ];
    for (text, needle) in cases {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains(needle), "{text}: {}", e.message);
    }
}

#[test]
fn english_schedule_fires_when_expected() {
    // Friday 2026-12-18 18:00 UTC: the next weekday 9am is Monday.
    let s = Schedule::from_english("every weekday at 9am").unwrap();
    assert_eq!(
        next_n(s.as_str(), utc(2026, 12, 18, 18, 0, 0), 2),
        ["2026-12-21 09:00:00", "2026-12-22 09:00:00"]
    );
}

#[test]
fn environment_lines_are_not_jobs() {
    let text = "MAILTO=a@b.example\nPATH = \"/usr/bin:/bin\"\nTZ=UTC\n* * * * * FOO=1 echo hi\n";
    let file = CronFile::parse(text).unwrap();
    assert_eq!(file.timezone.as_deref(), Some("UTC"));
    assert_eq!(file.env[1], ("PATH".into(), "/usr/bin:/bin".into()));
    assert_eq!(file.env.len(), 2);
    assert_eq!(file.entries[0].command, "FOO=1 echo hi");
}

#[test]
fn names_must_be_real_day_or_month_names() {
    for good in ["0 0 * * monday", "0 0 * jan-sept tue-thurs", "0 0 * january *"] {
        assert!(Schedule::parse(good).is_ok(), "{good}");
    }
    for bad in ["0 0 * * month", "0 0 * * sunny", "0 0 * junk *"] {
        assert!(Schedule::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn english_times_are_never_read_as_days_of_the_month() {
    for (text, expected) in [
        ("every weekday at 17.30", "30 17 * * mon-fri"),
        ("daily at 9 a.m.", "0 9 * * *"),
        ("daily at 9.30pm", "30 21 * * *"),
        ("on the 1 and 15 at noon", "0 12 1,15 * *"),
        (
            "every 15 minutes from monday through friday between 9am and 5pm",
            "*/15 9-16 * * mon-fri",
        ),
    ] {
        let s = Schedule::from_english(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(s.as_str(), expected, "{text}");
    }
    for text in ["every weekday at 9", "daily at 17", "9am and 17"] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("time or a day"), "{text}: {}", e.message);
    }
}

#[test]
fn english_month_ranges_and_impossible_weekday_dates() {
    let s = Schedule::from_english("january through march on the 1st at 9am").unwrap();
    assert_eq!(s.as_str(), "0 9 1 1,2,3 *");
    let s = Schedule::from_english("daily at 9am november to february").unwrap();
    assert_eq!(Schedule::parse("0 9 * 11,12,1,2 *").unwrap(), s);
    for text in [
        "first monday of the month at 9am",
        "last friday at 5pm",
        "9am on friday the 13th",
    ] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("can't express"), "{text}: {}", e.message);
    }
    assert!(Schedule::from_english("on the 1st and on mondays at 9am").is_ok());
}

#[test]
fn a_starred_day_field_must_match_together_with_the_other() {
    // Every second day, only when it is a Monday: Debian and cronie do the same.
    assert_eq!(
        next_n("0 0 */2 * mon", utc(2026, 1, 1, 0, 0, 0), 2),
        ["2026-01-05 00:00:00", "2026-01-19 00:00:00"]
    );
    let s: Schedule = "0 0 */2 * mon".parse().unwrap();
    assert_eq!(s.explain(), "At 00:00, every 2 days of the month, only on Monday");
}

#[test]
fn every_second_schedules_survive_the_repeated_hour() {
    // 02:10 the second time round, after the clocks went back.
    let from = DateTime::parse_from_rfc3339("2026-10-25T02:10:00+01:00")
        .unwrap()
        .with_timezone(&Amsterdam);
    for expr in ["* * * * * *", "*/5 * * * * *"] {
        let s: Schedule = expr.parse().unwrap();
        let next = s.next_after(&from).expect(expr);
        assert_eq!(next.to_rfc3339(), "2026-10-25T03:00:00+01:00", "{expr}");
    }
}

#[test]
fn matches_agrees_with_next_on_clock_change_days() {
    let s: Schedule = "30 2 * * *".parse().unwrap();
    let at = |text: &str| {
        DateTime::parse_from_rfc3339(text)
            .unwrap()
            .with_timezone(&Amsterdam)
    };
    // Spring: 02:30 does not exist, so the job runs at 03:00.
    assert!(s.matches(&at("2026-03-29T03:00:00+02:00")));
    // Autumn: 02:30 happens twice and the job runs only the first time.
    assert!(s.matches(&at("2026-10-25T02:30:00+02:00")));
    assert!(!s.matches(&at("2026-10-25T02:30:00+01:00")));
}

#[test]
fn english_bare_hour_after_at_is_not_a_second_date() {
    for text in ["on the 1st at 8", "annually on 25 december at 8"] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("could be a time or a day"), "{e}");
    }
    let s = Schedule::from_english("on the 1st and 15 at 8am").unwrap();
    assert_eq!(s.as_str(), "0 8 1,15 * *");
}

#[test]
fn english_never_drops_part_of_an_interval_with_a_time() {
    let ok = |text: &str| Schedule::from_english(text).unwrap().as_str().to_string();
    assert_eq!(ok("every minute at 9am"), "* 9 * * *");
    assert_eq!(ok("every 10 seconds at 9am"), "*/10 * 9 * * *");
    assert_eq!(ok("every 15 minutes at 9am"), "*/15 9 * * *");
    for text in [
        "every 15 minutes at 9:30",
        "every hour at 9:30",
        "every 2 hours at 9am",
    ] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("not both"), "{text}: {e}");
    }
}

#[test]
fn english_windows_never_run_outside_the_times_given() {
    for text in [
        "every 15 minutes between 9:30am and 5pm",
        "every 15 minutes between 9am and 5:30pm",
        "every hour between 9:30am and 5pm",
    ] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("partway through an hour"), "{text}: {e}");
    }
    let s = Schedule::from_english("every 15 minutes between 8am and 11:59pm").unwrap();
    assert_eq!(s.as_str(), "*/15 8-23 * * *");
}

#[test]
fn english_refuses_intervals_cron_would_space_unevenly() {
    for text in ["every 45 minutes", "every 40 seconds", "every 7 hours"] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("divide evenly"), "{text}: {e}");
    }
    let s = Schedule::from_english("every 5 hours between 9am and 8pm").unwrap();
    assert_eq!(s.as_str(), "0 9-19/5 * * *");
}

#[test]
fn cron_file_rejects_a_second_time_zone() {
    let errors =
        CronFile::parse("CRON_TZ=America/New_York\n0 9 * * * a\nCRON_TZ=Europe/London\n0 9 * * * b\n")
            .unwrap_err();
    assert_eq!(errors[0].line, 3);
    assert!(errors[0].message.contains("second time zone"), "{errors:?}");
    assert!(CronFile::parse("TZ=UTC\nCRON_TZ=UTC\n0 9 * * * a\n").is_ok());
}

#[test]
fn cron_file_may_start_with_a_byte_order_mark() {
    let file = CronFile::parse("\u{feff}TZ=Europe/Amsterdam\n0 3 * * * a\n").unwrap();
    assert_eq!(file.timezone.as_deref(), Some("Europe/Amsterdam"));
    let file = CronFile::parse("\u{feff}# nightly\n0 3 * * * a\n").unwrap();
    assert_eq!(file.entries.len(), 1);
}

#[test]
fn english_refuses_periods_that_would_run_far_too_often() {
    for text in [
        "every month on friday",
        "monthly on monday at 9am",
        "every year on friday",
        "every week on the 1st",
        "weekly on the 15th",
        "every week on march 3rd",
    ] {
        assert!(Schedule::from_english(text).is_err(), "{text}");
    }
    for (text, expr) in [
        ("every monday of every month at 9am", "0 9 * * mon"),
        ("every month on mondays", "0 0 * * mon"),
        ("every week on friday", "0 0 * * fri"),
        ("every year on fridays in march", "0 0 * 3 fri"),
        ("every week in january", "0 0 * 1 sun"),
        ("every year on march 3rd", "0 0 3 3 *"),
    ] {
        assert_eq!(Schedule::from_english(text).unwrap().as_str(), expr, "{text}");
    }
}

#[test]
fn english_refuses_a_weekday_on_a_date() {
    for text in ["every friday on the 13th", "on the 1st on mondays at 9am"] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("cron can't express"), "{text}: {e}");
    }
    let s = Schedule::from_english("on mondays and on the 1st").unwrap();
    assert_eq!(s.as_str(), "0 0 1 * mon");
}

#[test]
fn english_reads_ranges_written_with_a_hyphen() {
    for (text, expr) in [
        ("mon-fri at 9:30", "30 9 * * mon-fri"),
        ("every monday-friday at 9am", "0 9 * * mon-fri"),
        ("every hour from 9am-5pm", "0 9-16 * * *"),
        ("january-march on the 1st", "0 0 1 1,2,3 *"),
    ] {
        assert_eq!(Schedule::from_english(text).unwrap().as_str(), expr, "{text}");
    }
    let e = Schedule::from_english("every 15 minutes 9am-5pm").unwrap_err();
    assert!(e.message.contains("between"), "{e}");
}

#[test]
fn a_date_and_the_last_day_of_the_month_both_run() {
    for text in [
        "on the 15th and the last day of the month at 9am",
        "on the last day of the month and on the 15th at 9am",
    ] {
        let s = Schedule::from_english(text).unwrap();
        assert!(
            s.explain().contains("on the last day and the 15th of the month"),
            "{text}: {}",
            s.explain()
        );
        let from = chrono::DateTime::parse_from_rfc3339("2026-02-01T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let days: Vec<String> = s
            .upcoming(&from)
            .take(2)
            .map(|t| t.format("%m-%d").to_string())
            .collect();
        assert_eq!(days, ["02-15", "02-28"], "{text}");
    }
    assert!(Schedule::parse("0 9 */2,L * *").is_err());
    assert!(Schedule::from_english("every 2 days on the last day of the month").is_err());
}

#[test]
fn english_refuses_a_weekday_and_a_date_unless_joined_with_and() {
    for text in [
        "every weekday on the 1st at 9am",
        "on the last day of the month on weekdays at 9am",
        "at 9am on weekends on the 15th",
        "on the 1st of january on weekdays",
    ] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("can't express"), "{text}: {e}");
    }
    for (text, expr) in [
        ("on mondays and on the 1st at 9am", "0 9 1 * mon"),
        ("on the 1st of the month and on fridays at 9am", "0 9 1 * fri"),
        ("on the 15th and every weekend at 9am", "0 9 15 * sun,sat"),
    ] {
        assert_eq!(Schedule::from_english(text).unwrap().as_str(), expr, "{text}");
    }
}

#[test]
fn english_never_keeps_only_one_of_two_intervals_or_windows() {
    for text in [
        "every 15 minutes on weekdays and every hour on weekends",
        "every 10 minutes and every 15 minutes",
        "every 2 days and every 3 days",
        "every 15 minutes between 9am and 5pm and between 7pm and 9pm",
    ] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("use two schedules"), "{text}: {e}");
    }
    let s = Schedule::from_english("every 15 minutes every 2 hours").unwrap();
    assert_eq!(s.as_str(), "*/15 */2 * * *");
}

#[test]
fn english_refuses_to_mix_up_which_time_or_date_goes_with_which_day() {
    for text in [
        "weekdays at 9am and weekends at 11am",
        "at 9am on mondays and at 5pm on fridays",
        "on the 1st at 9am and the 15th at 5pm",
        "january 5th and march 10th",
        "on the 1st of january and the 15th of march",
        "every monday in january and every friday in june",
    ] {
        let e = Schedule::from_english(text).unwrap_err();
        assert!(e.message.contains("use two schedules"), "{text}: {e}");
    }
    for (text, expr) in [
        ("mondays at 9am and fridays at 9am", "0 9 * * mon,fri"),
        ("at 9am and 5pm on mondays and fridays", "0 9,17 * * mon,fri"),
        ("january 1st and march 1st", "0 0 1 1,3 *"),
    ] {
        assert_eq!(Schedule::from_english(text).unwrap().as_str(), expr, "{text}");
    }
}

#[test]
fn seconds_are_not_dropped_when_the_hours_step() {
    for (expr, text) in [
        ("30 15 */2 * * *", "At second 30, at minute 15, every 2 hours"),
        ("*/10 0 */6 * * *", "Every 10 seconds, at minute 0, every 6 hours"),
        ("* 0 */1 * * *", "Every second, at minute 0, every hour"),
        ("0 15 */2 * * *", "At :15, every 2 hours"),
    ] {
        assert_eq!(expr.parse::<Schedule>().unwrap().explain(), text, "{expr}");
    }
}

#[test]
fn percent_escapes_are_read_as_cron_reads_them() {
    let file = CronFile::parse("0 2 * * * tar czf \"b-$(date +\\%F).tgz\" .\n").unwrap();
    assert_eq!(file.entries[0].command, "tar czf \"b-$(date +%F).tgz\" .");
}
