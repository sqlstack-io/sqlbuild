//! Refuse unknown top-level keys of the project at `project_dir`.

use crate::discovery::_helpers::project::project_config::configured;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_config::project::main::check_project_keys::check_project_keys as check;

/// The loader's top-level key check of `sqlbuild_project.toml`, raised as `ProjectConfigError`.
pub fn check_project_keys(project_dir: &Bound<'_, PyAny>) -> PyResult<()> {
    configured(project_dir, check)
}
