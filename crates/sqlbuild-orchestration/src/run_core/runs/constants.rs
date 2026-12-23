//! Run limits a host-independent run core shares with its host.

/// `[server] stale_claim_timeout` when unset: how long a lost run blocks the nodes it may still write.
pub(crate) const DEFAULT_STALE_CLAIM_TIMEOUT_SECONDS: i64 = 1_800;

/// The shortest `stale_claim_timeout`, past the worker's longest control grace and the launcher's kill window.
pub(crate) const MIN_STALE_CLAIM_TIMEOUT_SECONDS: i64 = 900;

/// How long after its warehouse deadline a lost run's statements are taken to have stopped.
pub(crate) const WAREHOUSE_DEADLINE_MARGIN_SECONDS: i64 = 300;

/// The event a run's end is recorded as, holding its outcome, reason and reason code.
pub(crate) const RUN_TERMINATED_EVENT: &str = "run_terminated";
/// The server signalled a run's worker to stop.
pub(crate) const WORKER_SIGNALLED_EVENT: &str = "run_worker_signalled";

/// The code a node fails with when its provider is missing secrets.
pub(crate) const MISSING_SECRET_ERROR_CODE: &str = "D012";
/// How a worker's message for such a node starts, and the phrase after its variables.
pub(crate) const MISSING_SECRET_PREFIX: &str = "provider ";
pub(crate) const MISSING_SECRET_PHRASE: &str = " not set (missing from ";

/// The code a node fails with when its worker stopped or vanished while building it; the worker's own execution codes are `R001` to `R012`, `R014` and `R015`.
pub(crate) const WORKER_LOST_ERROR_CODE: &str = "R013";
/// The code a cancelled Python step ends with when its cleanup failed or overran its grace, or its worker was lost while it ran: external work it started may still be running.
pub const EXTERNAL_WORK_ERROR_CODE: &str = "R016";
