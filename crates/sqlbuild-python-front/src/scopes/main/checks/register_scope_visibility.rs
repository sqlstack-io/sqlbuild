//! Register the scope visibility functions and classes.

use crate::scopes::_helpers::checks::scope_visibility::resolve_scope_declaration_visibility;
use crate::scopes::_helpers::checks::scope_visibility::resolve_scope_visibility;
use crate::scopes::_helpers::checks::scope_visibility::scope_query_target;
use crate::scopes::_helpers::checks::scope_visibility::scope_resolve_path_visibility;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the scope visibility functions and classes.
pub fn register_scope_visibility(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(scope_query_target, module)?,
            wrap_pyfunction!(resolve_scope_visibility, module)?,
            wrap_pyfunction!(resolve_scope_declaration_visibility, module)?,
            wrap_pyfunction!(scope_resolve_path_visibility, module)?,
        ],
    )?;
    Ok(())
}
