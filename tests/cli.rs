//! Runs the built binary.

use std::process::Command;

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_atlas-cron"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn matches_answers_with_the_exit_code() {
    let at = |time| run(&["matches", "0 9 * * *", time, "--tz", "UTC"]).0;
    assert_eq!(at("2026-01-05 09:00"), 0);
    assert_eq!(at("2026-01-05 10:00"), 1);
}

#[test]
fn agenda_lists_runs_in_time_order() {
    let file = std::env::temp_dir().join(format!("agenda-{}.cron", std::process::id()));
    std::fs::write(&file, "30 9 * * * echo later\n0 9 * * * echo sooner\n").unwrap();
    let (code, out) = run(&[
        "agenda",
        file.to_str().unwrap(),
        "--tz",
        "UTC",
        "--from",
        "2026-01-05 00:00",
    ]);
    assert_eq!(code, 0);
    assert!(out.contains("2 run(s)"), "{out}");
    assert!(out.find("sooner").unwrap() < out.find("later").unwrap());
}

#[test]
fn agenda_marks_jobs_that_collide() {
    let file = std::env::temp_dir().join(format!("clash-{}.cron", std::process::id()));
    std::fs::write(&file, "0 9 * * * echo one\n0 9 * * * echo two\n").unwrap();
    let (_, out) = run(&[
        "agenda",
        file.to_str().unwrap(),
        "--tz",
        "UTC",
        "--from",
        "2026-01-05 00:00",
    ]);
    assert_eq!(out.matches("[same time]").count(), 2, "{out}");
}

#[test]
fn agenda_json_escapes_job_names() {
    let file = std::env::temp_dir().join(format!("json-{}.cron", std::process::id()));
    std::fs::write(&file, "0 9 * * * echo \"hi\"\n").unwrap();
    let path = file.to_str().unwrap();
    let (code, out) = run(&[
        "agenda",
        path,
        "--tz",
        "UTC",
        "--from",
        "2026-01-05 00:00",
        "--json",
    ]);
    assert_eq!(code, 0);
    assert!(out.contains(r#""at":"2026-01-05T09:00:00+00:00""#), "{out}");
    assert!(out.contains(r#"echo \"hi\""#), "{out}");
}

fn jobs(name: &str) -> std::path::PathBuf {
    let file = std::env::temp_dir().join(format!("{name}-{}.cron", std::process::id()));
    std::fs::write(
        &file,
        "0 9 * * * echo backup\n0 9 * * * echo report\n30 9 * * * echo mail\n",
    )
    .unwrap();
    file
}

#[test]
fn agenda_can_show_one_job() {
    let file = jobs("agenda-job");
    let (code, out) = run(&[
        "agenda",
        file.to_str().unwrap(),
        "--from",
        "2026-01-05 08:00",
        "--hours",
        "2",
        "--tz",
        "UTC",
        "--job",
        "REPORT",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("report") && !out.contains("backup"), "{out}");
}

#[test]
fn agenda_can_list_only_clashes() {
    let file = jobs("agenda-clash");
    let (code, out) = run(&[
        "agenda",
        file.to_str().unwrap(),
        "--from",
        "2026-01-05 08:00",
        "--hours",
        "2",
        "--tz",
        "UTC",
        "--clashes",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("backup") && out.contains("report") && !out.contains("mail"),
        "{out}"
    );
}

#[test]
fn job_and_clashes_show_what_the_job_collides_with() {
    let file = jobs("agenda-both");
    let (code, out) = run(&[
        "agenda",
        file.to_str().unwrap(),
        "--from",
        "2026-01-05 08:00",
        "--hours",
        "2",
        "--tz",
        "UTC",
        "--job",
        "backup",
        "--clashes",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("backup") && out.contains("report") && !out.contains("mail"),
        "{out}"
    );
}

#[test]
fn reboot_jobs_run_once_when_the_runner_starts() {
    let file = std::env::temp_dir().join(format!("reboot-{}.cron", std::process::id()));
    std::fs::write(&file, "@reboot echo started-up\n").unwrap();
    let (code, out) = run(&["check", file.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("1 job(s) OK"), "{out}");
    let (code, out) = run(&["run", file.to_str().unwrap(), "--dry-run"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(out.matches("would run: echo started-up").count(), 1, "{out}");
}
