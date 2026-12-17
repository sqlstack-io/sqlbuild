//! Register the scope loading functions and classes.

use crate::scopes::main::load_or_build_scope_index::load_or_build_scope_index;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the scope loading functions and classes.
pub fn register_scope_loading(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [load_or_build_scope_index]);
    Ok(())
}
