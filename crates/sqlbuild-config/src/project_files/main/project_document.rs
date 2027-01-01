//! Read a project's document with its configuration folder joined in.

use crate::project_files::main::combined_project::combined_project;
use crate::project_files::models::CombinedProject;
use dagnet_discovery::toml::main::load_toml::load_toml;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use std::path::Path;

/// `sqlbuild_project.toml` in `project_dir`, with every section of its `config_dir` folder joined in.
pub fn project_document(project_dir: &Path) -> Result<CombinedProject, String> {
    let path = project_dir.join(PROJECT_CONFIG_FILENAME);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let document = load_toml(&text).map_err(|error| {
        format!(
            "{PROJECT_CONFIG_FILENAME} contains invalid TOML: {}",
            error.message
        )
    })?;
    combined_project(project_dir, &text, document)
}
