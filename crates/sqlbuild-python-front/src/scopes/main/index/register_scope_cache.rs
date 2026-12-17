//! Register the scope cache functions and classes.

use crate::scopes::_helpers::index::scope_cache::scope_index_fingerprint;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the scope cache functions and classes.
pub fn register_scope_cache(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(scope_index_fingerprint, module)?])?;
    Ok(())
}
