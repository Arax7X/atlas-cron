//! A small in-process job runner.

use crate::schedule::{ParseError, Schedule};
use chrono::{DateTime, TimeZone, Utc};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration as StdDuration;

type Task = Arc<dyn Fn() + Send + Sync + 'static>;

struct Job {
    name: String,
    schedule: Schedule,
    task: Task,
    running: Arc<AtomicBool>,
    next: Option<DateTime<Utc>>,
}

/// What happened to a job when it came due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fired {
    /// The job was started on its own thread.
    Started(String),
    /// The previous run was still going, so this run was skipped.
    SkippedOverlap(String),
}

/// Cloneable handle that stops [`Scheduler::run`] from any thread.
#[derive(Clone, Default, Debug)]
pub struct StopHandle(Arc<AtomicBool>);

impl StopHandle {
    pub fn stop(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Runs closures on cron schedules in a given time zone.
///
/// Each run happens on its own thread. If a job is still running when it comes
/// due again, that run is skipped instead of piling up.
///
/// ```no_run
/// use atlas_cron::Scheduler;
/// let mut s = Scheduler::new(chrono::Utc);
/// s.add("heartbeat", "*/10 * * * * *", || println!("still alive")).unwrap();
/// s.run();
/// ```
pub struct Scheduler<Tz: TimeZone> {
    tz: Tz,
    jobs: Vec<Job>,
    stop: StopHandle,
}

impl<Tz: TimeZone> std::fmt::Debug for Scheduler<Tz> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scheduler")
            .field(
                "jobs",
                &self
                    .jobs
                    .iter()
                    .map(|j| (&j.name, j.schedule.as_str()))
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl<Tz> Scheduler<Tz>
where
    Tz: TimeZone + Send + Sync + 'static,
    Tz::Offset: Send + Sync,
{
    pub fn new(tz: Tz) -> Self {
        Scheduler {
            tz,
            jobs: Vec::new(),
            stop: StopHandle::default(),
        }
    }

    /// Adds a job. Fails if the expression doesn't parse.
    pub fn add<F>(&mut self, name: impl Into<String>, expr: &str, task: F) -> Result<&mut Self, ParseError>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let schedule = Schedule::parse(expr)?;
        let next = self.next_for(&schedule, Utc::now());
        self.jobs.push(Job {
            name: name.into(),
            schedule,
            task: Arc::new(task),
            running: Arc::new(AtomicBool::new(false)),
            next,
        });
        Ok(self)
    }

    /// Number of jobs.
    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// Names and next run times, soonest first.
    pub fn upcoming(&self) -> Vec<(String, DateTime<Tz>)> {
        let mut list: Vec<_> = self
            .jobs
            .iter()
            .filter_map(|j| j.next.map(|n| (j.name.clone(), n.with_timezone(&self.tz))))
            .collect();
        list.sort_by_key(|(_, t)| t.clone());
        list
    }

    /// The soonest time any job is due.
    pub fn next_due(&self) -> Option<DateTime<Utc>> {
        self.jobs.iter().filter_map(|j| j.next).min()
    }

    /// Starts every job due at or before `now` and schedules its next run.
    /// Useful for tests and custom loops; [`Scheduler::run`] calls it for you.
    pub fn run_due(&mut self, now: DateTime<Utc>) -> Vec<Fired> {
        let mut fired = Vec::new();
        let tz = self.tz.clone();
        for job in &mut self.jobs {
            let Some(due) = job.next else { continue };
            if due > now {
                continue;
            }
            job.next = job
                .schedule
                .next_after(&now.with_timezone(&tz))
                .map(|t| t.with_timezone(&Utc));

            if job.running.swap(true, Ordering::SeqCst) {
                fired.push(Fired::SkippedOverlap(job.name.clone()));
                continue;
            }
            let task = job.task.clone();
            let running = job.running.clone();
            thread::Builder::new()
                .name(format!("atlas-cron:{}", job.name))
                .spawn(move || {
                    struct Reset(Arc<AtomicBool>);
                    impl Drop for Reset {
                        fn drop(&mut self) {
                            self.0.store(false, Ordering::SeqCst);
                        }
                    }
                    let _reset = Reset(running);
                    task();
                })
                .expect("failed to spawn job thread");
            fired.push(Fired::Started(job.name.clone()));
        }
        fired
    }

    /// A handle that stops [`Scheduler::run`].
    pub fn stop_handle(&self) -> StopHandle {
        self.stop.clone()
    }

    /// Blocks and runs jobs until stopped. Sleeps between runs instead of polling.
    pub fn run(&mut self) {
        while !self.stop.is_stopped() {
            let Some(due) = self.next_due() else { return };
            let wait = (due - Utc::now()).to_std().unwrap_or_default();
            // Sleep in short slices so a stop request is noticed quickly and
            // system sleep or clock changes don't push runs far off.
            thread::sleep(wait.min(StdDuration::from_millis(500)));
            if Utc::now() >= due {
                self.run_due(Utc::now());
            }
        }
    }

    fn next_for(&self, schedule: &Schedule, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        schedule
            .next_after(&now.with_timezone(&self.tz))
            .map(|t| t.with_timezone(&Utc))
    }
}
