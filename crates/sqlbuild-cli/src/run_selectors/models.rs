//! Where a command reads past runs from, and what it reads.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value as Json;
use sqlbuild_orchestration::runs::models::PastRunResults;
use sqlbuild_orchestration::setting_sources::models::SettingSource;
use uuid::Uuid;

/// Where a command's run selectors read past runs from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PastRunSource {
    /// A server, with the `sqb login` session for it.
    Server {
        origin: String,
        ca: Option<PathBuf>,
        location_id: Uuid,
        target: String,
    },
    /// The local SQLite Recall store.
    Recall { store: PathBuf },
    /// Neither can be read, and why.
    Unavailable(String),
}

/// One past run's results as node keys; failed audits are `audit:<name>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PastRunKeys {
    pub selected: BTreeSet<String>,
    pub failed: BTreeSet<String>,
    pub skipped: BTreeSet<String>,
}

/// The settings a past run recorded, by setting name, with its cursor window in place of any cursor flags; a command that selects from the run starts from them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PastRunSettings {
    /// The run the typed ID names, in full.
    pub run_id: String,
    pub settings: BTreeMap<String, Json>,
}

impl From<&PastRunResults> for PastRunSettings {
    fn from(run: &PastRunResults) -> Self {
        Self {
            run_id: run.run_id.to_string(),
            settings: run.settings.clone(),
        }
    }
}

/// A command with the settings of the past run it selects from as flags, and where each of its settings came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InheritedCommand {
    pub argv: Vec<String>,
    pub sources: Vec<SettingSource>,
}
