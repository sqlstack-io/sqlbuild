//! Read `[git]` from `sqlbuild_project.toml`.

use crate::project::errors::LoadFailure;
use crate::project::models::{ConfigPaths, GitConfig};

/// `[git]` of the project: the ref `--since @base` names and the paths `--since` extracts.
pub fn load_git_config(paths: &ConfigPaths) -> Result<GitConfig, LoadFailure> {
    crate::project::_helpers::documents::git_config(paths)
}
