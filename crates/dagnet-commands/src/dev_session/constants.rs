use std::time::Duration;
/// How often finished and newly started runs are read for event lines.
pub(crate) const RUN_POLL: Duration = Duration::from_secs(2);
/// Why `dev` stops when the code location exits by itself.
pub(crate) const LOCATION_STOPPED: &str = "the code location stopped unexpectedly";
/// How long aborted roles get to unwind after the grace period.
pub(crate) const ABORT_WAIT: Duration = Duration::from_millis(300);
