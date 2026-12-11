//! Size the decoded-snapshot cache, and log what it did every few minutes.

use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::sync::watch;

use crate::snapshots::_helpers::whole_snapshot::{SNAPSHOT_NODES, cache_summary};
use crate::snapshots::constants::SNAPSHOT_CACHE_SUMMARY_SECONDS;
use crate::snapshots::models::SnapshotCacheLimit;

/// Give the process's decoded-snapshot cache `limit` at once, then, until `stopped` turns true, log one summary line each period in which the cache read or dropped a snapshot.
pub fn snapshot_cache_summaries(
    limit: SnapshotCacheLimit,
    mut stopped: watch::Receiver<bool>,
) -> impl Future<Output = ()> + Send + 'static {
    SNAPSHOT_NODES.capacity.store(limit.0, Ordering::Relaxed);
    async move {
        let period = Duration::from_secs(SNAPSHOT_CACHE_SUMMARY_SECONDS);
        let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        loop {
            tokio::select! {
                _ = ticks.tick() => {}
                _ = stopped.wait_for(|stopped| *stopped) => return,
            }
            if let Some(line) = cache_summary(&SNAPSHOT_NODES) {
                eprintln!("{line}");
            }
        }
    }
}
