//! Register the migrations functions and classes.

use crate::plan_output::_helpers::migrations::format_pre_build;
use crate::plan_output::_helpers::migrations::render_old_name;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the migrations functions and classes.
pub fn register_migrations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(format_pre_build, module)?,
            wrap_pyfunction!(render_old_name, module)?,
        ],
    )?;
    Ok(())
}
