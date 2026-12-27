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
