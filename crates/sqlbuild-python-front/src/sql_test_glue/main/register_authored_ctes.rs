//! Register the authored ctes functions and classes.

use crate::sql_test_glue::main::validate_authored_sql_test_ctes::validate_authored_sql_test_ctes;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the authored ctes functions and classes.
pub fn register_authored_ctes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [validate_authored_sql_test_ctes]);
    Ok(())
}
