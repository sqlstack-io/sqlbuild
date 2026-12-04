//! `recall_store_file`: the SQLite file each command of a target writes its Recall history to.

use std::path::{Path, PathBuf};

use crate::settings::main::resolve_recall_settings::resolve_recall_settings;
use crate::settings::models::{SettingsRequest, StoreLocation, StorePurpose};

/// The SQLite file commands on `selected_target` record into; `None` when Recall is off, writes elsewhere or its settings do not resolve, since a command then records nothing.
#[must_use]
pub fn recall_store_file(project_dir: &Path, selected_target: Option<String>) -> Option<PathBuf> {
    let settings = match resolve_recall_settings(&SettingsRequest {
        project_dir: project_dir.to_path_buf(),
        selected_target,
        purpose: StorePurpose::Record,
    }) {
        Ok(settings) => settings,
        Err(_unresolved) => return None,
    };
    match settings.store {
        StoreLocation::Sqlite { path } if settings.enabled => Some(path),
        _ => None,
    }
}
