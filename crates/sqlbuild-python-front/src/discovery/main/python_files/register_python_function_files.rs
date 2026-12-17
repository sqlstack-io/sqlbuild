//! Register the python function files functions and classes.

use crate::discovery::main::python_files::discover_python_function_files::discover_python_function_files;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the python function files functions and classes.
pub fn register_python_function_files(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [discover_python_function_files]);
    Ok(())
}
