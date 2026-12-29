//! Table rows for local worker supervision.

use dagnet_cli::run_processes::models::RunProcessExit;

pub(super) struct SupervisorExitTestCase {
    pub(super) description: &'static str,
    pub(super) cause: Option<&'static str>,
    pub(super) cancelled: bool,
    pub(super) expected_code: &'static str,
}

pub(super) struct WatchdogTestCase {
    pub(super) description: &'static str,
    pub(super) status: dagnet_server::groups::models::RunStatus,
    pub(super) heartbeat_age: i64,
    pub(super) cancelled: bool,
    pub(super) expected_reason: Option<&'static str>,
}

/// A local worker whose process group is registered, and what supervision then sees of its exit.
pub(super) struct RecordExitTestCase {
    pub(super) description: &'static str,
    /// The group the worker leads: unique per case, since the stop switch is shared by the process, and never a real process ID.
    pub(super) group: u32,
    pub(super) seen: Option<RunProcessExit>,
    /// Whether a forced stop still signals the group afterwards.
    pub(super) expected_registered: bool,
}

/// A run claim with `request`'s fields set, and what its worker's invocation context names.
pub(super) struct InvocationContextTestCase {
    pub(super) description: &'static str,
    pub(super) request: serde_json::Value,
    pub(super) expected_group_run_id: Option<&'static str>,
    pub(super) expected_retry_number: Option<u64>,
}

/// A variable of the server's environment, and whether its snapshot_files must not inherit it.
pub(super) struct WorkerVariableTestCase {
    pub(super) description: &'static str,
    pub(super) name: &'static str,
    pub(super) expected_excluded: bool,
}
