//! Register the compile usages functions and classes.

use crate::scopes::_helpers::relationships::compile_usages::model_schema_scope_usages;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the compile usages functions and classes.
pub fn register_compile_usages(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(model_schema_scope_usages, module)?],
    )?;
    Ok(())
}
