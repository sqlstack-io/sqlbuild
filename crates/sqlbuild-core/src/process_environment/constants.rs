//! The variables that tell child processes which env file their parent loaded, or why it could not.

/// Optional command-output context supplied by the calling integration.
pub const INVOCATION_CONTEXT_ENV: &str = "SQLBUILD_INVOCATION_CONTEXT_JSON";

/// Set on every child: the project env file this process tree loaded and the names it took from it.
pub const ENV_FILE_MARKER_VARIABLE: &str = "SQLBUILD_ENV_FILE_LOADED";

/// Set on a run worker whose env file can't be read: the reason, naming the line but never a value.
pub const ENV_FILE_ERROR_VARIABLE: &str = "SQLBUILD_ENV_FILE_ERROR";

/// Set on a run worker that compiles a snapshot's file copy: the location's own project, whose env file, local databases and run history it uses.
pub const PROJECT_STATE_DIR_VARIABLE: &str = "SQLBUILD_PROJECT_STATE_DIR";

/// Set on a run worker: the bearer the run reports with.
pub const RUN_TOKEN_VARIABLE: &str = "SQLBUILD_RUN_TOKEN";
