//! Register the macro arguments functions and classes.

use crate::render::_helpers::calls::macro_arguments::parse_macro_arguments;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the macro arguments functions and classes.
pub fn register_macro_arguments(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(parse_macro_arguments, module)?])?;
    Ok(())
}
