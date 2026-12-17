//! Register the hook entries functions and classes.

use crate::discovery::_helpers::headers::hook_entries::serialize_hook_entries;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the hook entries functions and classes.
pub fn register_hook_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [serialize_hook_entries]);
    Ok(())
}
