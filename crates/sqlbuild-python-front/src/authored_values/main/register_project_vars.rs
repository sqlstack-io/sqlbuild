//! Register the project vars functions and classes.

use crate::authored_values::main::render_project_var_text::render_project_var_text;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the project vars functions and classes.
pub fn register_project_vars(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(render_project_var_text, module)?])?;
    Ok(())
}
