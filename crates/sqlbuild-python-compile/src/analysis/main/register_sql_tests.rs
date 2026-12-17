//! Register the sql tests functions and classes.

use crate::analysis::_helpers::sql_tests::extract_sql_tests_json;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the sql tests functions and classes.
pub fn register_sql_tests(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(extract_sql_tests_json, module)?])?;
    Ok(())
}
