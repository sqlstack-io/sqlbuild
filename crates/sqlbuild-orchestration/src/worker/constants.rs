//! How a worker retries its last report when the server is briefly unavailable.

use std::time::Duration;

/// Attempts at reporting a refusal before the supervisor's exit reason stands in for it.
pub(crate) const REFUSAL_ATTEMPTS: usize = 3;
/// The wait between attempts.
pub(crate) const REFUSAL_RETRY_DELAY: Duration = Duration::from_millis(200);
/// What a server answers while its store is busy.
pub(crate) const STORE_BUSY_STATUS: u16 = 503;
/// Sets how long a worker keeps building and retrying while the control server is unreachable, as a duration such as `5m`; past it the worker stops with an error naming the outage.
pub(crate) const CONTROL_GRACE_VARIABLE: &str = "SQLBUILD_RUN_PROCESS_CONTROL_GRACE";
/// The grace period without `CONTROL_GRACE_VARIABLE`.
pub(crate) const DEFAULT_CONTROL_GRACE: Duration = Duration::from_secs(300);
/// `[server] max_cancel_grace` when unset: the longest a supervisor waits for a worker's stopping Python steps, whatever grace they report.
pub const DEFAULT_MAX_CANCEL_GRACE: Duration = Duration::from_secs(600);
