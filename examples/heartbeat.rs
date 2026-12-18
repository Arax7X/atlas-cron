//! Runs two jobs in-process. Try it with: cargo run --example heartbeat
use atlas_cron::Scheduler;
use chrono_tz::Europe::Amsterdam;

fn main() {
    let mut scheduler = Scheduler::new(Amsterdam);

    scheduler
        .add("heartbeat", "*/5 * * * * *", || println!("♥ still alive"))
        .unwrap()
        .add("report", "0 * * * * *", || println!("📊 start of a new minute"))
        .unwrap();

    for (name, at) in scheduler.upcoming() {
        println!("next {name:<10} {}", at.format("%H:%M:%S %Z"));
    }

    // Stop after 20 seconds so the example ends on its own.
    let stop = scheduler.stop_handle();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(20));
        stop.stop();
    });
    scheduler.run();
}
