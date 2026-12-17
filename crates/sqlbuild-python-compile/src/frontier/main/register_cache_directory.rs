//! Register the cache directory functions and classes.

use crate::frontier::_helpers::cache_directory::compiler_cache_directory;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the cache directory functions and classes.
pub fn register_cache_directory(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(compiler_cache_directory, module)?],
    )?;
    Ok(())
}
