//! Register the safety functions and classes.

use crate::plan_output::_helpers::safety::serialize_maximum_start_safety;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the safety functions and classes.
pub fn register_safety(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [serialize_maximum_start_safety]);
    Ok(())
}
