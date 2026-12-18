//! Register the allocation functions and classes.

use crate::cost_telemetry::_helpers::allocation::allocate_run_cost;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the allocation functions and classes.
pub fn register_allocation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(allocate_run_cost, module)?])?;
    Ok(())
}
