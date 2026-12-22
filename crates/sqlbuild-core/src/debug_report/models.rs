//! `sqb debug` report lines and the facts they are built from.

use dagnet_project::debug_report::models::EnvFileMarker;
use dagnet_project::debug_report::models::{DebugLine, DebugStatus};

/// Every section of the `sqb debug` report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DebugReport {
    pub runtime: Vec<DebugLine>,
    pub configuration: Vec<DebugLine>,
    pub providers: Vec<DebugLine>,
    pub connection: Vec<DebugLine>,
    /// How many provider secret settings the environment leaves unset.
    pub missing_secrets: usize,
    /// Exact local database paths, not the shortened display values in connection lines.
    pub local_files: Vec<String>,
    /// The adapter's warehouse history reads wake billed compute, so an idle location defers interval syncs.
    pub history_reads_wake_compute: bool,
}

impl DebugReport {
    /// No line reports an error.
    #[must_use]
    pub fn success(&self) -> bool {
        [
            &self.runtime,
            &self.configuration,
            &self.providers,
            &self.connection,
        ]
        .into_iter()
        .flatten()
        .all(|line| line.status != Some(DebugStatus::Error))
    }
}

/// The resolved project, adapter, target and namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugProjectFacts {
    /// The project config file, as Python prints the path.
    pub project_file: String,
    /// The local config file, when it exists.
    pub local_file: Option<String>,
    pub project_name: String,
    pub adapter_name: String,
    pub target_name: Option<String>,
    pub connection_name: Option<String>,
    /// The effective database, when it is a non-empty string.
    pub database: Option<String>,
    /// The effective schema, when it is a non-empty string.
    pub schema: Option<String>,
    /// The env file this process tree loaded, `None` when no launcher loaded one.
    pub env_file: Option<EnvFileMarker>,
}

/// One command group's warehouse as `sqb debug` resolved it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WarehouseCheck {
    /// The adapter has no session warehouse, but the target authors one at `source`.
    NotUsed {
        group: String,
        adapter_name: String,
        source: String,
    },
    /// The adapter has no warehouse to select, so the name a job gives at `source` is not applied.
    NotApplied {
        group: String,
        adapter_name: String,
        source: String,
    },
    Unresolved {
        group: String,
        error: String,
    },
    Resolved {
        group: String,
        warehouse: Option<String>,
        source: String,
    },
}

/// One connection setting value, as Python would print it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionValue {
    /// `None`.
    Null,
    /// A `bool`, `int` or `float`, as `str(value)`; never shortened.
    Scalar(String),
    /// Any other value, as `str(value)`.
    Text(String),
}

/// What the live connection and `SELECT 1` checks found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionCheck {
    /// `--no-connection` was passed.
    Skipped,
    /// Connecting raised this message.
    ConnectFailed(String),
    /// Connected; the query raised this message when it failed.
    Connected { query_error: Option<String> },
}

/// Why `sqb debug` failed: the first failed check as an error type, code and message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugFailure {
    pub error_type: String,
    pub error_code: String,
    pub message: String,
}
