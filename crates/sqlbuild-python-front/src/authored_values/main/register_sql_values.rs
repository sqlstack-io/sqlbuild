//! Register the sql values functions and classes.

use crate::authored_values::_helpers::sql_values::normalize_sql_value;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the sql values functions and classes.
pub fn register_sql_values(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [normalize_sql_value]);
    Ok(())
}
