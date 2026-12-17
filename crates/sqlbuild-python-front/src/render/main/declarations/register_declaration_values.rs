//! Register the declaration values functions and classes.

use crate::render::_helpers::declarations::declaration_values::build_native_declaration_contexts;
use crate::render::_helpers::declarations::declaration_values::resolve_declaration_context;
use crate::render::main::declarations::render_enum_member_value::render_enum_member_value;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the declaration values functions and classes.
pub fn register_declaration_values(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_native_declaration_contexts,
            render_enum_member_value,
            resolve_declaration_context
        ]
    );
    Ok(())
}
