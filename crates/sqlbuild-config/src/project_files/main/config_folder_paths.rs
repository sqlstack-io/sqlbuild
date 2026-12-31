//! `config_folder_paths`: the folder a project's `config_dir` names, if it names a valid one.

use crate::project_files::_helpers::layout::config_folder;
use dagnet_discovery::toml::main::load_toml::load_toml;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use std::path::{Path, PathBuf};

/// The configuration folder of the project in `project_dir`; none without a valid `config_dir`.
#[must_use]
pub fn config_folder_paths(project_dir: &Path) -> Vec<PathBuf> {
    let found = std::fs::read_to_string(project_dir.join(PROJECT_CONFIG_FILENAME))
        .map_err(|error| error.to_string())
        .and_then(|text| load_toml(&text).map_err(|error| error.message))
        .and_then(|document| config_folder(project_dir, &document))
        .unwrap_or_default();
    found.into_iter().map(|(_, folder)| folder).collect()
}
