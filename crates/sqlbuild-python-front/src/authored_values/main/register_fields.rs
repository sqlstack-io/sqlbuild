//! Register the fields functions and classes.

use crate::authored_values::_helpers::fields::optional_named_bool;
use crate::authored_values::_helpers::fields::optional_named_string;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the fields functions and classes.
pub fn register_fields(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [optional_named_string, optional_named_bool]);
    Ok(())
}
