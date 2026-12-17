//! Register the startup inputs functions and classes.

use crate::compile_command::_helpers::invocation::startup_inputs::startup_input_stamps;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the startup inputs functions and classes.
pub fn register_startup_inputs(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [startup_input_stamps]);
    Ok(())
}
