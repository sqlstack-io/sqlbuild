//! `project_table`: the project file joined with its configuration folder, as a `toml` table.

use crate::configuration::_helpers::toml_value::toml_value;
use sqlbuild_config::project_files::main::project_document::project_document;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use std::path::Path;

/// The project file joined with its configuration folder, or `None` without a project file.
pub fn project_table(project_dir: &Path) -> Result<Option<toml::Table>, String> {
    if !project_dir.join(PROJECT_CONFIG_FILENAME).is_file() {
        return Ok(None);
    }
    let project = project_document(project_dir)?;
    Ok(toml_value(&project.document)?.as_table().cloned())
}
