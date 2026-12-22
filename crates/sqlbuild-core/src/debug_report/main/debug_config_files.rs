//! The project and local config files of a project directory.

use std::path::{Path, PathBuf};

use crate::constants::PROJECT_CONFIG_FILENAME;
use crate::debug_report::constants::LOCAL_CONFIG_FILENAME;
use crate::debug_report::models::DebugConfigFiles;

/// The project config file, and the local one when it exists.
#[must_use]
pub fn debug_config_files(project_dir: &Path) -> DebugConfigFiles {
    let local_path: PathBuf = project_dir.join(LOCAL_CONFIG_FILENAME);
    DebugConfigFiles {
        project_file: project_dir.join(PROJECT_CONFIG_FILENAME),
        local_file: local_path.exists().then_some(local_path),
    }
}
