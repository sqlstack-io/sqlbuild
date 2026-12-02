//! The project whose env file, local databases and run history a process uses.

use std::path::{Path, PathBuf};

use crate::process_environment::constants::PROJECT_STATE_DIR_VARIABLE;
use crate::process_environment::main::environment_var_os::environment_var_os;

/// `project_dir`, or the location's own project when this process is a run worker compiling a snapshot's file copy.
#[must_use]
pub fn state_project_dir(project_dir: &Path) -> PathBuf {
    environment_var_os(PROJECT_STATE_DIR_VARIABLE)
        .map_or_else(|| project_dir.to_path_buf(), PathBuf::from)
}
