//! The project and local config files of a project directory.

use std::path::Path;

use crate::constants::PROJECT_CONFIG_FILENAME;
use crate::debug_report::constants::LOCAL_CONFIG_FILENAME;
use dagnet_project::debug_report::models::DebugConfigFiles;

/// The project config file, and the local one when it exists.
#[must_use]
pub fn debug_config_files(project_dir: &Path) -> DebugConfigFiles {
    dagnet_project::debug_report::main::debug_config_files::debug_config_files(
        project_dir,
        (PROJECT_CONFIG_FILENAME, None),
        (LOCAL_CONFIG_FILENAME, None),
    )
}
