//! Register the relationship names functions and classes.

use crate::scopes::_helpers::relationships::relationship_names::scope_expected_model_names;
use crate::scopes::_helpers::relationships::relationship_names::scope_test_ctes;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the relationship names functions and classes.
pub fn register_relationship_names(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [scope_expected_model_names, scope_test_ctes]);
    Ok(())
}
