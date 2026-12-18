//! Register the safety functions and classes.

use crate::plan_output::_helpers::safety::serialize_maximum_start_safety;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the safety functions and classes.
pub fn register_safety(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(serialize_maximum_start_safety, module)?],
    )?;
    Ok(())
}
