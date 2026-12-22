//! Refuse unknown top-level keys of `sqlbuild_project.toml`.

use crate::project::errors::LoadFailure;
use crate::project::models::ConfigPaths;

/// The loader's top-level key check, for commands that read only part of the project file.
pub fn check_project_keys(paths: &ConfigPaths) -> Result<(), LoadFailure> {
    crate::project::_helpers::documents::project_top_level_keys(paths)
}
