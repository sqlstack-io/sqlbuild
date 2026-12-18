//! Register the startup inputs functions and classes.

use crate::compile_command::_helpers::invocation::startup_inputs::startup_input_stamps;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the startup inputs functions and classes.
pub fn register_startup_inputs(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(startup_input_stamps, module)?])?;
    Ok(())
}
