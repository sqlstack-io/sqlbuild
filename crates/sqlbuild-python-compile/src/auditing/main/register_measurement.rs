//! Register the measurement functions and classes.

use crate::auditing::_helpers::measurement::evaluate_measurement;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the measurement functions and classes.
pub fn register_measurement(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(evaluate_measurement, module)?])?;
    Ok(())
}
