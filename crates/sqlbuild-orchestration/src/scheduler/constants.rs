//! Leadership timing is shared by embedded and standalone schedulers.

/// Renew well before another process may take over a stopped scheduler.
pub const RENEW_INTERVAL_SECONDS: u64 = 5;
/// A stopped holder cannot delay failover for more than this database-clock interval.
pub const LEASE_TTL_SECONDS: i64 = 30;
/// Stop renewing after two lease periods without a scheduler step completing.
pub(crate) const STEP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
pub(crate) const RESTART_WINDOW: std::time::Duration = std::time::Duration::from_secs(600);
pub(crate) const MAX_RESTARTS: usize = 3;
/// A lease renewal that has waited this long logs what it waits on: half the renewal interval, before the next renewal is due and long before the lease can lapse.
pub(crate) const SLOW_RENEWAL: std::time::Duration =
    std::time::Duration::from_millis(RENEW_INTERVAL_SECONDS * 500);
/// A lease check with less than this left logs its step: the step runs long enough to risk a fence.
pub(crate) const NEAR_LEASE_END_SECONDS: i64 = 10;
/// The same step fenced this many times in a row fails the Scheduler row of server health and backs off.
pub(crate) const REPEATED_FENCES: u32 = 3;
/// Bound a calendar declaration, including due times carried over a republish.
pub const MAX_TICKS_PER_BATCH: usize = 10_000;
/// The most due times a cron catch-up tick counts one by one; a tick that covers more records one past this.
pub const MISSED_COUNT_LIMIT: usize = 100_000;
/// Covered and skipped ticks older than this are deleted.
pub(crate) const TICK_RETENTION_DAYS: i64 = 30;
pub(crate) const TICK_RETENTION_BATCH: usize = 100;
/// Batches per cleanup pass; a longer backlog resumes next cycle, after the lease renews.
pub(crate) const TICK_RETENTION_BATCHES_PER_PASS: usize = 10;
pub(crate) const TICK_RETENTION_INTERVAL_SECONDS: u64 = 60;
/// A trigger whose stored job or snapshot can't be read is evaluated again after this long, so it never holds the scheduler in a busy loop.
pub(crate) const UNREADABLE_TRIGGER_RETRY_SECONDS: i64 = 60;
/// A sensor whose check failed is checked again after this long, so it never holds the scheduler in a busy loop.
pub(crate) const FAILED_SENSOR_RETRY_SECONDS: i64 = 60;
/// Why a sensor is skipped after its check failed, before the error itself.
pub(crate) const FAILED_SENSOR: &str =
    "this sensor's check failed and was skipped; it is checked again in a minute";
/// Why a trigger is skipped while its stored job or snapshot can't be read.
pub(crate) const UNREADABLE_TRIGGER: &str = "this trigger's job was published by an earlier SQLBuild release and can't be read; it runs again after its location publishes again";
/// How long scheduler cycles may stop at the control database's statement limit in a row before health says the scheduler is failing; any cycle that completes starts it again.
pub(crate) const TIMED_OUT_FAILING_AFTER: std::time::Duration = std::time::Duration::from_secs(600);
/// The longest wait between retries while the worker launcher keeps failing: one lease renewal interval, so the scheduler keeps its lease through a long outage.
pub(crate) const LAUNCHER_RETRY_CEILING: std::time::Duration =
    std::time::Duration::from_secs(RENEW_INTERVAL_SECONDS);
/// How many times the launcher retry wait doubles from one second before the ceiling caps it.
pub(crate) const LAUNCHER_BACKOFF_DOUBLINGS: u32 = 3;
