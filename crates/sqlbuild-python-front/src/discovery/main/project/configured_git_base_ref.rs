//! `[git] base_ref` of the project at `project_dir`, which `--since @base` names.

use crate::discovery::_helpers::project::project_config::configured;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_config::project::errors::LoadFailure;
use sqlbuild_config::project::main::load_git_config::load_git_config;
use sqlbuild_config::project::models::ConfigPaths;

fn base_ref(paths: &ConfigPaths) -> Result<Option<String>, LoadFailure> {
    load_git_config(paths).map(|config| config.base_ref)
}

/// `[git] base_ref` of the project at `project_dir`, which `--since @base` names.
pub fn configured_git_base_ref(project_dir: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    configured(project_dir, base_ref)
}
