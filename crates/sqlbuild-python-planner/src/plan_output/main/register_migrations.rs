//! Register the migrations functions and classes.

use crate::plan_output::_helpers::migrations::format_pre_build;
use crate::plan_output::_helpers::migrations::render_old_name;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the migrations functions and classes.
pub fn register_migrations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [format_pre_build, render_old_name]);
    Ok(())
}
