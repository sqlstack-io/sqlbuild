//! Write the requests the server's Recall writer dropped to the server log.

use std::sync::atomic::Ordering;

use dagnet_server::health::models::ServerHealth;

/// Log the requests dropped since `logged` were counted, with `reason`, and return the count now logged.
pub(crate) fn log_dropped_requests(health: &ServerHealth, logged: u64, reason: &str) -> u64 {
    let dropped = health.dropped_requests.load(Ordering::Relaxed);
    if dropped > logged {
        eprintln!(
            "server_requests_dropped records={} total={dropped} reason={reason:?}",
            dropped - logged
        );
    }
    dropped
}
