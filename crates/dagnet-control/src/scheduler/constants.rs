//! Scheduler leadership timing and tick bounds, shared by embedded and standalone schedulers.

/// Renew well before another process may take over a stopped scheduler.
pub const RENEW_INTERVAL_SECONDS: u64 = 5;
/// A stopped holder cannot delay failover for more than this database-clock interval.
pub const LEASE_TTL_SECONDS: i64 = 30;
/// A lease renewal that has waited this long logs what it waits on: half the renewal interval, before the next renewal is due and long before the lease can lapse.
pub const SLOW_RENEWAL: std::time::Duration =
    std::time::Duration::from_millis(RENEW_INTERVAL_SECONDS * 500);
/// A lease check with less than this left logs its step: the step runs long enough to risk a fence.
pub(crate) const NEAR_LEASE_END_SECONDS: i64 = 10;
/// Bound a calendar declaration, including due times carried over a republish.
pub const MAX_TICKS_PER_BATCH: usize = 10_000;
/// The most due times a cron catch-up tick counts one by one; a tick that covers more records one past this.
pub const MISSED_COUNT_LIMIT: usize = 100_000;
