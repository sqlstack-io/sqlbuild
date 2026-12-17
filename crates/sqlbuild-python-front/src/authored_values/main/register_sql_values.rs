//! Register the sql values functions and classes.

use crate::authored_values::_helpers::sql_values::normalize_sql_value;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the sql values functions and classes.
pub fn register_sql_values(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(normalize_sql_value, module)?])?;
    Ok(())
}
