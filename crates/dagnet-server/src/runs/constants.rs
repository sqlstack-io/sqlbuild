/// The most node keys one statement lists.
pub const NODES_PER_STATEMENT: usize = 500;
/// On a run someone asked to cancel, naming who and why.
pub const CANCEL_REQUESTED_EVENT: &str = "run_cancel_requested";
/// A person forced a cancel already in progress.
pub const FORCE_CANCEL_REQUESTED_EVENT: &str = "run_force_cancel_requested";
/// A Python step whose cancel callbacks are running, with the grace its worker may take to stop it.
pub const NODE_STOPPING_EVENT: &str = "run_node_stopping";

/// The scheduler's event for a claimed run; a group member's also lists what it read without waiting for.
pub const RUN_CLAIMED_EVENT: &str = "run_claimed";
/// The event a claimed run records for the nodes it waits for, each with the run holding it.
pub const NODE_WAITS_EVENT: &str = "run_node_waits";
/// The key of a group member's `run_claimed` payload listing the upstream members it reads without waiting for.
pub const NOT_WAITED_FOR_KEY: &str = "not_waited_for";
/// The event a waiting run records when a release hands it nodes, with the run that released them.
pub const NODE_WAITS_CLEARED_EVENT: &str = "run_node_waits_cleared";

pub(crate) const FILE_SLOT_PREFIX: &str = "file:";
pub const HEARTBEAT_TIMEOUT_SECONDS: i64 = 45;
pub const MONITOR_BATCH_SIZE: usize = 100;
/// The most silent runs one control-store writer turn marks unresponsive; a monitor pass takes further turns up to `MONITOR_BATCH_SIZE`, so a backlog never holds the writer for a turn that grows with it.
pub const STALE_RUNS_PER_TURN: usize = 10;

/// The kinds of event queuing a run appends, in order; the last one's storage cursor is the run's.
pub(crate) const QUEUED_EVENT_KINDS: [&str; 2] = ["run_requested", "run_queued"];

pub(crate) const RERUN_AUDIT_TAG: &[u8] = b"rerun-request";

/// The UUID version of the run IDs the server derives from other IDs, which people may not supply.
pub(crate) const DERIVED_RUN_ID_VERSION: usize = 5;

pub const NODE_PENDING: &str = "pending";

pub const NODE_RUNNING: &str = "running";

pub const NODE_FAILED: &str = "failed";

/// The run node status `skipped:` selects.
pub const SKIPPED_RUN_NODE_STATUS: &str = "skipped";

/// The node states a rerun from failure, an automatic retry and a group treat as unfinished, as a SQL list.
pub const UNFINISHED_NODE_STATUSES: &str = "'failed','skipped','cancelled','not_run'";

/// Who requests a run's automatic `[retry]` follow-ups.
pub const RETRY_ACTOR: &str = "system:retry";
