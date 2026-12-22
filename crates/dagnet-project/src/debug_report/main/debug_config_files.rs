use crate::debug_report::models::DebugConfigFiles;
use std::path::{Path, PathBuf};
fn existing_path(project_dir: &Path, preferred: &str, legacy: Option<&str>) -> PathBuf {
    let preferred_path: PathBuf = project_dir.join(preferred);
    if preferred_path.exists() {
        return preferred_path;
    }
    if let Some(legacy_path) = legacy.map(|name| project_dir.join(name))
        && legacy_path.exists()
    {
        return legacy_path;
    }
    preferred_path
}

pub fn debug_config_files(
    project_dir: &Path,
    (project, legacy_project): (&str, Option<&str>),
    (local, legacy_local): (&str, Option<&str>),
) -> DebugConfigFiles {
    let local_path = existing_path(project_dir, local, legacy_local);
    DebugConfigFiles {
        project_file: existing_path(project_dir, project, legacy_project),
        local_file: local_path.exists().then_some(local_path),
    }
}
