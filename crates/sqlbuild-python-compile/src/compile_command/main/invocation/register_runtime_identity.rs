//! Register the runtime identity functions and classes.

use crate::compile_command::_helpers::invocation::runtime_identity::interpreter_identity;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the runtime identity functions and classes.
pub fn register_runtime_identity(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [interpreter_identity]);
    Ok(())
}
