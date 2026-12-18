//! Register the key checks functions and classes.

use crate::discovery::_helpers::headers::key_checks::unknown_mapping_keys;
use crate::discovery::_helpers::headers::key_checks::unsupported_keys_help;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the key checks functions and classes.
pub fn register_key_checks(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(unknown_mapping_keys, module)?,
            wrap_pyfunction!(unsupported_keys_help, module)?,
        ],
    )?;
    Ok(())
}
