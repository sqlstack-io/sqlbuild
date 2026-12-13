//! `[git] since_include` of the project at `project_dir`: the paths `--since` extracts with the base.

use crate::discovery::_helpers::project::project_config::configured;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_config::project::errors::LoadFailure;
use sqlbuild_config::project::main::load_git_config::load_git_config;
use sqlbuild_config::project::models::ConfigPaths;

fn since_include(paths: &ConfigPaths) -> Result<Vec<String>, LoadFailure> {
    load_git_config(paths).map(|config| config.since_include)
}

/// `[git] since_include` of the project at `project_dir`, empty when unset.
pub fn configured_git_since_include(project_dir: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    configured(project_dir, since_include)
}
