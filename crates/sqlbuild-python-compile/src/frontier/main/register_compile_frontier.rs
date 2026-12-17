//! Register the compile frontier functions and classes.

use crate::frontier::_helpers::compile_frontier::compile_frontier;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the compile frontier functions and classes.
pub fn register_compile_frontier(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [compile_frontier]);
    Ok(())
}
