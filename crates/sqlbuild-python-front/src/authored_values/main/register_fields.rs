//! Register the fields functions and classes.

use crate::authored_values::_helpers::fields::optional_named_bool;
use crate::authored_values::_helpers::fields::optional_named_string;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the fields functions and classes.
pub fn register_fields(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(optional_named_string, module)?,
            wrap_pyfunction!(optional_named_bool, module)?,
        ],
    )?;
    Ok(())
}
