use std::time::Duration;
/// How often finished and newly started runs are read for event lines.
pub(crate) const RUN_POLL: Duration = Duration::from_secs(2);
/// Why `dev` stops when the code location exits by itself.
pub(crate) const LOCATION_STOPPED: &str = "the code location stopped unexpectedly";
/// How long aborted roles get to unwind after the grace period.
pub(crate) const ABORT_WAIT: Duration = Duration::from_millis(300);
/// `dev` could not start.
pub(crate) const START_FAILURE_STATUS: i32 = 2;
/// A service failed after `dev` was ready.
pub(crate) const RUN_FAILURE_STATUS: i32 = 1;
/// How long tasks left over after `dev` ends get before the process exits.
pub(crate) const RUNTIME_SHUTDOWN: Duration = Duration::from_millis(200);
