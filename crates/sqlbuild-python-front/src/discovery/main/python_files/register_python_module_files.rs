//! Register the python module files functions and classes.

use crate::discovery::_helpers::python_files::python_module_files::discover_python_module_files;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the python module files functions and classes.
pub fn register_python_module_files(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [discover_python_module_files]);
    Ok(())
}
