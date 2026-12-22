/// How long one `--wait` poll holds its response open, inside both clients' request timeouts.
pub(crate) const REPUBLISH_POLL_SECONDS: u64 = 10;
/// How long `location republish --wait` waits unless told otherwise.
pub(crate) const REPUBLISH_TIMEOUT_SECONDS: u64 = 600;
/// Failed generation lookups in a row, while the location still checks in, after which it reports a failed load.
pub(crate) const LOOKUP_FAILURES_REPORTED: u32 = 3;

/// `dev` names at most this many changed inputs per change event.
pub(crate) const CHANGED_PATHS_SHOWN: usize = 3;
