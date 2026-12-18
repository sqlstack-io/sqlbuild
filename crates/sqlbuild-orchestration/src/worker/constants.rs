//! How a worker retries its last report when the server is briefly unavailable.

use std::time::Duration;

/// Attempts at reporting a refusal before the supervisor's exit reason stands in for it.
pub(crate) const REFUSAL_ATTEMPTS: usize = 3;
/// The wait between attempts.
pub(crate) const REFUSAL_RETRY_DELAY: Duration = Duration::from_millis(200);
/// What a server answers while its store is busy.
pub(crate) const STORE_BUSY_STATUS: u16 = 503;
/// Sets how long a worker keeps building and retrying while the control server is unreachable, as a duration such as `5m`; past it the worker stops with an error naming the outage.
pub(crate) const CONTROL_GRACE_VARIABLE: &str = "SQLBUILD_WORKER_CONTROL_GRACE";
/// The grace period without `CONTROL_GRACE_VARIABLE`.
pub(crate) const DEFAULT_CONTROL_GRACE: Duration = Duration::from_secs(300);
/// The server stops a worker whose run it hasn't had a heartbeat from for this long, and only then releases the run's claims.
pub const WORKER_SILENCE_LIMIT: Duration = Duration::from_secs(600);
/// What a worker leaves between stopping itself and the server's silence limit: a heartbeat interval, a request timeout and cancelling its statements.
pub(crate) const CONTROL_STOP_MARGIN: Duration = Duration::from_secs(120);
/// The longest grace period, so a worker always stops itself before the server would stop it.
pub(crate) const MAX_CONTROL_GRACE: Duration =
    Duration::from_secs(WORKER_SILENCE_LIMIT.as_secs() - CONTROL_STOP_MARGIN.as_secs());
/// How often a worker sends its heartbeat.
pub(crate) const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(10);
/// The first wait before retrying a request the server didn't answer; each later wait doubles.
pub(crate) const OUTAGE_FIRST_WAIT: Duration = Duration::from_millis(200);
/// The longest wait between retries during an outage.
pub(crate) const OUTAGE_LONGEST_WAIT: Duration = Duration::from_secs(5);
/// The most changes a worker sends in one request.
pub(crate) const OUTBOX_BATCH_CHANGES: usize = 200;
/// How long the first queued change waits for others to share its request.
pub(crate) const OUTBOX_BATCH_WINDOW: Duration = Duration::from_millis(250);
/// The most changes queued before a reporting thread waits for the sender.
pub(crate) const OUTBOX_QUEUED_CHANGES: usize = 10_000;

/// How much of a conflicting change's content the outbox quotes in its anomaly.
pub(crate) const CHANGE_OPENING_CHARS: usize = 400;
/// How long a supervisor waits after SIGTERM before it kills a worker with no Python step reported stopping.
pub const STOP_WAIT: Duration = Duration::from_secs(60);
/// `[server] max_cancel_grace` when unset: the longest a supervisor waits for a worker's stopping Python steps, whatever grace they report.
pub const DEFAULT_MAX_CANCEL_GRACE: Duration = Duration::from_secs(600);
/// The shortest grace a worker gives Python steps it stops after losing its server.
pub const MIN_LOST_CONTROL_GRACE: Duration = Duration::from_secs(5);
