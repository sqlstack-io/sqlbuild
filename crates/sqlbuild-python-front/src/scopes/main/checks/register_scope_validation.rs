//! Register the scope validation functions and classes.

use crate::scopes::_helpers::checks::scope_validation::scope_placement_validated_index;
use crate::scopes::_helpers::checks::scope_validation::scope_relocated_declarations;
use crate::scopes::main::checks::validate_scope_index::validate_scope_index;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the scope validation functions and classes.
pub fn register_scope_validation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            validate_scope_index,
            scope_placement_validated_index,
            scope_relocated_declarations
        ]
    );
    Ok(())
}
