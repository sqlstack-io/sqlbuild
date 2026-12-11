//! Size the decoded-snapshot cache, and log what it did every few minutes.

use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::snapshots::_helpers::whole_snapshot::{SNAPSHOT_NODES, cache_summary};
use crate::snapshots::constants::SNAPSHOT_CACHE_SUMMARY_SECONDS;
use crate::snapshots::models::SnapshotCacheLimit;

/// Give the server's decoded-snapshot cache `limit` at once, then, for as long as the returned future runs, log one summary line each period in which the cache read or dropped a snapshot.
pub(crate) fn snapshot_cache_summaries(
    limit: SnapshotCacheLimit,
) -> impl Future<Output = ()> + Send + 'static {
    SNAPSHOT_NODES.capacity.store(limit.0, Ordering::Relaxed);
    async {
        let period = Duration::from_secs(SNAPSHOT_CACHE_SUMMARY_SECONDS);
        let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        loop {
            ticks.tick().await;
            if let Some(line) = cache_summary(&SNAPSHOT_NODES) {
                eprintln!("{line}");
            }
        }
    }
}
