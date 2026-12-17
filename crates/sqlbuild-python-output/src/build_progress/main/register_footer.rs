//! Register the footer functions and classes.

use crate::build_progress::_helpers::footer::format_build_footer;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the footer functions and classes.
pub fn register_footer(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(format_build_footer, module)?])?;
    Ok(())
}
