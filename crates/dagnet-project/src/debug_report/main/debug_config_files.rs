use crate::debug_report::models::DebugConfigFiles;
use std::path::{Path, PathBuf};

/// The project's `project` config file, and its `local` one when it exists.
pub fn debug_config_files(project_dir: &Path, project: &str, local: &str) -> DebugConfigFiles {
    let local_path: PathBuf = project_dir.join(local);
    DebugConfigFiles {
        project_file: project_dir.join(project),
        local_file: local_path.exists().then_some(local_path),
    }
}
