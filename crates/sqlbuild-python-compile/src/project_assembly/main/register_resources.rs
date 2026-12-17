//! Register the resources functions and classes.

use crate::project_assembly::_helpers::resources::sql_syntax_error;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the resources functions and classes.
pub fn register_resources(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(sql_syntax_error, module)?])?;
    Ok(())
}
