//! How long a stop may take, and the exit status of each reason.

use std::time::Duration;

/// Roles get this long to stop on their own; then their processes are killed.
pub const STOP_GRACE: Duration = Duration::from_millis(800);
/// After the grace period, this long more before the process exits whatever is still running.
pub const STOP_DEADLINE: Duration = Duration::from_millis(2_500);
/// `q`: a stop that was asked for.
pub(crate) const QUIT_STATUS: i32 = 0;
/// Ctrl+C or SIGINT, as shells report it.
pub(crate) const INTERRUPT_STATUS: i32 = 130;
/// SIGHUP, as shells report it.
pub(crate) const HANGUP_STATUS: i32 = 129;
/// SIGTERM, as shells report it.
pub(crate) const TERMINATE_STATUS: i32 = 143;
