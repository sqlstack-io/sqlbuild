//! Register the measurement functions and classes.

use crate::auditing::_helpers::measurement::evaluate_measurement;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the measurement functions and classes.
pub fn register_measurement(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [evaluate_measurement]);
    Ok(())
}
