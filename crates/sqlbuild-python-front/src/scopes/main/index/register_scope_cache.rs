//! Register the scope cache functions and classes.

use crate::scopes::_helpers::index::scope_cache::scope_index_fingerprint;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the scope cache functions and classes.
pub fn register_scope_cache(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [scope_index_fingerprint]);
    Ok(())
}
