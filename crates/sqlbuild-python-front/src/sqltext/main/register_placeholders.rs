//! Register the placeholders functions and classes.

use crate::sqltext::_helpers::placeholders::substitute_placeholder_defaults;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the placeholders functions and classes.
pub fn register_placeholders(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [substitute_placeholder_defaults]);
    Ok(())
}
