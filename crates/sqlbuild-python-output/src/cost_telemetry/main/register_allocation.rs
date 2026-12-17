//! Register the allocation functions and classes.

use crate::cost_telemetry::_helpers::allocation::allocate_run_cost;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the allocation functions and classes.
pub fn register_allocation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [allocate_run_cost]);
    Ok(())
}
