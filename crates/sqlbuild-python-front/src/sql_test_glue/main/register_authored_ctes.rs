//! Register the authored ctes functions and classes.

use crate::sql_test_glue::main::validate_authored_sql_test_ctes::validate_authored_sql_test_ctes;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the authored ctes functions and classes.
pub fn register_authored_ctes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(validate_authored_sql_test_ctes, module)?],
    )?;
    Ok(())
}
