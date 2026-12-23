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
