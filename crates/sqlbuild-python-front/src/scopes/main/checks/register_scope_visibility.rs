//! Register the scope visibility functions and classes.

use crate::scopes::_helpers::checks::scope_visibility::resolve_scope_declaration_visibility;
use crate::scopes::_helpers::checks::scope_visibility::resolve_scope_visibility;
use crate::scopes::_helpers::checks::scope_visibility::scope_query_target;
use crate::scopes::_helpers::checks::scope_visibility::scope_resolve_path_visibility;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the scope visibility functions and classes.
pub fn register_scope_visibility(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            scope_query_target,
            resolve_scope_visibility,
            resolve_scope_declaration_visibility,
            scope_resolve_path_visibility
        ]
    );
    Ok(())
}
