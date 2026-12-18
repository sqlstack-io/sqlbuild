//! Register the python function files functions and classes.

use crate::discovery::main::python_files::discover_python_function_files::discover_python_function_files;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the python function files functions and classes.
pub fn register_python_function_files(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(discover_python_function_files, module)?],
    )?;
    Ok(())
}
