//! Register the macro arguments functions and classes.

use crate::render::_helpers::calls::macro_arguments::parse_macro_arguments;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the macro arguments functions and classes.
pub fn register_macro_arguments(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [parse_macro_arguments]);
    Ok(())
}
