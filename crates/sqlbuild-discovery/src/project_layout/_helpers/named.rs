//! The top-level entries holding what `sqb dev` writes, named env files and the config folder.

use std::path::{Path, PathBuf};

use sqlbuild_config::env_file::main::named_env_files::named_env_files;
use sqlbuild_config::project_files::main::config_folder_paths::config_folder_paths;
use sqlbuild_core::constants::{DEVELOPMENT_CONTROL_FILE_ENV, DEVELOPMENT_OUTPUT_FOLDER_ENV};

use crate::project_layout::_helpers::written::entries_holding;

/// The top-level entries of `root` holding the control store file and run output `sqb dev` names.
pub(crate) fn written_entries(root: &Path) -> Vec<String> {
    let written: Vec<PathBuf> = [DEVELOPMENT_CONTROL_FILE_ENV, DEVELOPMENT_OUTPUT_FOLDER_ENV]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect();
    entries_holding(root, &written)
}

/// The top-level entries of `root` holding an env file its `env_file` settings name.
pub(crate) fn env_file_entries(root: &Path) -> Vec<String> {
    entries_holding(root, &named_env_files(root))
}

/// The top-level entry of `root` holding the folder its `config_dir` names.
pub(crate) fn config_folder_entries(root: &Path) -> Vec<String> {
    entries_holding(root, &config_folder_paths(root))
}
