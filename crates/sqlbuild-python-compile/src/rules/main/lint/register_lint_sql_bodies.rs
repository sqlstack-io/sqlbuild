//! Register the lint sql bodies functions and classes.

use crate::rules::_helpers::lint::lint_sql_bodies::lint_native_sql_bodies;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the lint sql bodies functions and classes.
pub fn register_lint_sql_bodies(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(lint_native_sql_bodies, module)?])?;
    Ok(())
}
