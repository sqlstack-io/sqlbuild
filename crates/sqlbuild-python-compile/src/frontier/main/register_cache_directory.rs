//! Register the cache directory functions and classes.

use crate::frontier::_helpers::cache_directory::compiler_cache_directory;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the cache directory functions and classes.
pub fn register_cache_directory(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [compiler_cache_directory]);
    Ok(())
}
