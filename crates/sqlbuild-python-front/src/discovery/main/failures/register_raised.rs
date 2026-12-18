//! Register the raised functions and classes.

use crate::discovery::_helpers::failures::raised::_oracle_read_error;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the raised functions and classes.
pub fn register_raised(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(_oracle_read_error, module)?])?;
    Ok(())
}
