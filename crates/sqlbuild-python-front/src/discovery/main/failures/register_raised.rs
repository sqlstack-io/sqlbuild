//! Register the raised functions and classes.

use crate::discovery::_helpers::failures::raised::_oracle_read_error;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the raised functions and classes.
pub fn register_raised(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [_oracle_read_error]);
    Ok(())
}
