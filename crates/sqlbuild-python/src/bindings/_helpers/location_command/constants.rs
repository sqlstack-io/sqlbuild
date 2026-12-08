use sqlbuild_orchestration::runs::models::RunCommand;

/// Location actions accepted by the interpreter-side one-shot publisher.
pub(crate) const PUBLISH_ACTION: &str = "publish";

/// Workers verify the pinned nodes and environment without reevaluating declarations.
pub(crate) const EXECUTE_ACTION: &str = "execute";

/// The native implementation each frozen run command dispatches to.
pub(crate) const COMMAND_IMPLEMENTATIONS: [(RunCommand, &str); 7] = [
    (RunCommand::Build, "run_build_command"),
    (RunCommand::Test, "run_test_command"),
    (RunCommand::Seed, "run_seed_command"),
    (RunCommand::Audit, "run_audit_command"),
    (RunCommand::Freshness, "run_freshness_command"),
    (RunCommand::Clone, "run_clone_command"),
    (RunCommand::Janitor, "run_janitor_command"),
];

/// DuckDB's message when another process, such as a running build, holds the database file.
pub(crate) const DUCKDB_LOCK_CONFLICT: &str = "Conflicting lock is held";

/// The runtime request key of a plan preview: `{"plan": {"argv", "copy"}}`.
pub(crate) const PLAN_REQUEST: &str = "plan";
/// The plan step of reading a newer synced copy of the warehouse state into the runtime.
pub(crate) const LOADING_SYNCED_STATE: &str = "Loading the synced warehouse state";
/// The code of a failed plan preview whose error names none.
pub(crate) const PLAN_FAILED_CODE: &str = "plan_failed";
