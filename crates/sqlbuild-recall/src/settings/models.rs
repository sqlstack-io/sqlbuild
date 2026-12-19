//! Resolved Recall settings for one invocation.

use std::path::PathBuf;

use dagnet_discovery::models::ConfigValue;

use crate::settings::constants::{
    AUDIT_ERROR_OUTCOME, AUDIT_WARN_OUTCOME, DEFAULT_SQLITE_MAX_OUTPUT_BYTES,
};

/// Where Recall writes or reads.
#[derive(Clone, Debug, PartialEq)]
pub enum StoreLocation {
    /// A SQLite file, written natively.
    Sqlite { path: PathBuf },
    /// An existing ClickHouse database, written through the ClickHouse adapter's connection.
    ClickHouse {
        connection: String,
        /// The connection options `connect()` receives: `adapter` removed, `${env:...}` expanded.
        config: Vec<(String, ConfigValue)>,
        database: String,
    },
    /// A connection whose adapter this build cannot write Recall rows to yet.
    Unsupported { connection: String, adapter: String },
}

impl StoreLocation {
    /// The per-stream output limit when none is configured: bounded for the local file, which every command writes; a ClickHouse store, sized by its operator, records everything.
    #[must_use]
    pub fn default_max_output_bytes(&self) -> Option<u64> {
        match self {
            Self::Sqlite { .. } => Some(DEFAULT_SQLITE_MAX_OUTPUT_BYTES),
            Self::ClickHouse { .. } | Self::Unsupported { .. } => None,
        }
    }
}

/// The effective settings: target, store and policies.
#[derive(Clone, Debug, PartialEq)]
pub struct RecallSettings {
    pub enabled: bool,
    /// The effective target; `None` for commands without one.
    pub target: Option<String>,
    /// The store of the request's purpose: where this invocation's history is written, or where `sqb recall` reads it.
    pub store: StoreLocation,
    /// The configured write connection, `None` for the built-in local store.
    pub write_connection: Option<String>,
    /// The configured read connection, `None` for the built-in local store.
    pub read_connection: Option<String>,
    pub retention_days: u32,
    pub shutdown_timeout_ms: u64,
    pub diagnostics_min_severity: String,
    /// Bytes of each output stream recorded, half from its start and half from its end; `None` records everything.
    pub max_output_bytes: Option<u64>,
    pub project_name: Option<String>,
    pub project_adapter: Option<String>,
    pub destination_database: Option<String>,
    pub destination_schema: Option<String>,
    /// Which audit outcomes keep their evidence rows as an artifact.
    pub audit_evidence: AuditEvidence,
    /// Whether each command records its run settings, as `recall.record_settings` sets it; on by default.
    pub record_settings: bool,
}

/// Which audit outcomes keep their evidence rows in Recall, as `recall.audit_evidence` sets it; evidence holds data values from the audited relation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuditEvidence {
    /// Warnings and errors: `warn-and-error`.
    #[default]
    WarnAndError,
    /// Errors only: `error`.
    Error,
    /// None: `off`.
    Off,
}

impl AuditEvidence {
    /// The mode `recall.audit_evidence` names; anything else is the default.
    #[must_use]
    pub fn from_setting(setting: Option<&str>) -> Self {
        match setting {
            Some("error") => Self::Error,
            Some("off") => Self::Off,
            _ => Self::WarnAndError,
        }
    }

    /// The `recall.audit_evidence` value naming this mode.
    #[must_use]
    pub fn setting(self) -> &'static str {
        match self {
            Self::WarnAndError => "warn-and-error",
            Self::Error => "error",
            Self::Off => "off",
        }
    }

    /// Whether an audit with `outcome` keeps its evidence.
    #[must_use]
    pub fn keeps(self, outcome: &str) -> bool {
        match self {
            Self::WarnAndError => [AUDIT_WARN_OUTCOME, AUDIT_ERROR_OUTCOME].contains(&outcome),
            Self::Error => outcome == AUDIT_ERROR_OUTCOME,
            Self::Off => false,
        }
    }
}

/// Which connection an invocation uses, so only that one is resolved and its environment references expanded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorePurpose {
    /// Recording the invocation's own history through `write_connection`.
    Record,
    /// `sqb recall query`, `schema` and `output` through `read_connection`.
    Read,
}

/// What selects the settings: the project directory, the `--target` option and the connection used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsRequest {
    pub project_dir: PathBuf,
    pub selected_target: Option<String>,
    pub purpose: StorePurpose,
}
