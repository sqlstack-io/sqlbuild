//! Write requests the server dropped instead of recording them in Recall to the server log.

/// One `server_requests_dropped` log line: how many requests were just dropped, the server's total, and why.
pub(crate) fn log_dropped_requests(records: u64, total: u64, reason: &str) {
    eprintln!("server_requests_dropped records={records} total={total} reason={reason:?}");
}
