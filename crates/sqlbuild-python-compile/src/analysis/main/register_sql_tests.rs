//! Register the sql tests functions and classes.

use crate::analysis::_helpers::sql_tests::extract_sql_tests_json;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the sql tests functions and classes.
pub fn register_sql_tests(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [extract_sql_tests_json]);
    Ok(())
}
