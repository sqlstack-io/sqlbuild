//! How long a stop may take, and the exit status of each reason.

use std::time::Duration;

/// With a run active, its cancellation gets this long before the stop forces it.
pub(crate) const CANCEL_DEADLINE: Duration = Duration::from_secs(30);
/// How often a stop checks whether the runs it cancels have ended.
pub(crate) const CANCEL_POLL: Duration = Duration::from_millis(250);
/// The newest runs a stop looks through for ones to cancel.
pub(crate) const RUN_SCAN: u32 = 100;
/// Who a stop's cancellations name in the audit log.
pub(crate) const DEV_ACTOR: &str = "local-development";
/// The role a stop's cancellations are granted by: the local control store's owner.
pub(crate) const DEV_GRANTING_ROLE: &str = "control-store-owner";
/// Why a stop cancels a run.
pub(crate) const CANCEL_REASON: &str = "sqb dev stopped";
/// What a forced stop prints on the terminal before it exits.
pub(crate) const FORCED_LINE: &str = "\u{b7} sqb dev stopped (forced)\n";
/// `sqb dev` could not start.
pub(crate) const START_FAILURE_STATUS: i32 = 2;
/// A service failed after `sqb dev` was ready.
pub(crate) const RUN_FAILURE_STATUS: i32 = 1;
/// How long aborted roles get to unwind after the grace period.
pub(crate) const ABORT_WAIT: Duration = Duration::from_millis(300);
/// How long tasks left over after `sqb dev` ends get before the process exits.
pub(crate) const RUNTIME_SHUTDOWN: Duration = Duration::from_millis(200);
