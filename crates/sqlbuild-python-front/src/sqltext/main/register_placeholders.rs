//! Register the placeholders functions and classes.

use crate::sqltext::_helpers::placeholders::substitute_placeholder_defaults;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the placeholders functions and classes.
pub fn register_placeholders(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(substitute_placeholder_defaults, module)?],
    )?;
    Ok(())
}
