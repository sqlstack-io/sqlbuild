//! Register the compile frontier functions and classes.

use crate::frontier::_helpers::compile_frontier::compile_frontier;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the compile frontier functions and classes.
pub fn register_compile_frontier(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(compile_frontier, module)?])?;
    Ok(())
}
