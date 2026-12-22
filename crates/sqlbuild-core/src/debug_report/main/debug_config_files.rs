//! The project and local config files of a project directory.

use std::path::Path;

use crate::constants::PROJECT_CONFIG_FILENAME;
use crate::debug_report::constants::{
    LEGACY_LOCAL_CONFIG_FILENAME, LEGACY_PROJECT_CONFIG_FILENAME, LOCAL_CONFIG_FILENAME,
};
use dagnet_project::debug_report::models::DebugConfigFiles;

/// The preferred config files, or their legacy YAML names when only those exist.
#[must_use]
pub fn debug_config_files(project_dir: &Path) -> DebugConfigFiles {
    dagnet_project::debug_report::main::debug_config_files::debug_config_files(
        project_dir,
        (
            PROJECT_CONFIG_FILENAME,
            Some(LEGACY_PROJECT_CONFIG_FILENAME),
        ),
        (LOCAL_CONFIG_FILENAME, Some(LEGACY_LOCAL_CONFIG_FILENAME)),
    )
}
