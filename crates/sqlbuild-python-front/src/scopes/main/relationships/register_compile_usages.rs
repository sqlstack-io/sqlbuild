//! Register the compile usages functions and classes.

use crate::scopes::_helpers::relationships::compile_usages::model_schema_scope_usages;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the compile usages functions and classes.
pub fn register_compile_usages(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [model_schema_scope_usages]);
    Ok(())
}
