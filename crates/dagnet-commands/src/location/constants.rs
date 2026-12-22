/// How long one `--wait` poll holds its response open, inside both clients' request timeouts.
pub(crate) const REPUBLISH_POLL_SECONDS: u64 = 10;
/// How long `location republish --wait` waits unless told otherwise.
pub(crate) const REPUBLISH_TIMEOUT_SECONDS: u64 = 600;
