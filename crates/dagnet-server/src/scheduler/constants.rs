//! How the scheduler cycle retries, backs off, prunes ticks and words a skipped trigger.

/// The same step fenced this many times in a row fails the Scheduler row of server health and backs off.
pub(crate) const REPEATED_FENCES: u32 = 3;
/// Covered and skipped ticks older than this are deleted.
pub(crate) const TICK_RETENTION_DAYS: i64 = 30;
pub(crate) const TICK_RETENTION_BATCH: usize = 100;
/// Batches per cleanup pass; a longer backlog resumes next cycle, after the lease renews.
pub(crate) const TICK_RETENTION_BATCHES_PER_PASS: usize = 10;
pub(crate) const TICK_RETENTION_INTERVAL_SECONDS: u64 = 60;
/// How long scheduler cycles may stop at the control database's statement limit in a row before health says the scheduler is failing; any cycle that completes starts it again.
pub(crate) const TIMED_OUT_FAILING_AFTER: std::time::Duration = std::time::Duration::from_secs(600);
/// The longest wait between retries while the worker launcher keeps failing: one lease renewal interval, so the scheduler keeps its lease through a long outage.
pub(crate) const LAUNCHER_RETRY_CEILING: std::time::Duration =
    std::time::Duration::from_secs(dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS);
/// How many times the launcher retry wait doubles from one second before the ceiling caps it.
pub(crate) const LAUNCHER_BACKOFF_DOUBLINGS: u32 = 3;
/// Stop renewing after two lease periods without a scheduler step completing.
pub(crate) const STEP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
/// Stalls inside this window count toward `MAX_RESTARTS`.
pub(crate) const RESTART_WINDOW: std::time::Duration = std::time::Duration::from_secs(600);
/// Stalls within `RESTART_WINDOW` after which the scheduler fails health instead of restarting again.
pub(crate) const MAX_RESTARTS: usize = 3;
