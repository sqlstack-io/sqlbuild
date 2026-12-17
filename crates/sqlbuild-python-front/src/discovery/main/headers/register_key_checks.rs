//! Register the key checks functions and classes.

use crate::discovery::_helpers::headers::key_checks::unknown_mapping_keys;
use crate::discovery::_helpers::headers::key_checks::unsupported_keys_help;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the key checks functions and classes.
pub fn register_key_checks(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [unknown_mapping_keys, unsupported_keys_help]);
    Ok(())
}
