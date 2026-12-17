//! Register the relationship names functions and classes.

use crate::scopes::_helpers::relationships::relationship_names::scope_expected_model_names;
use crate::scopes::_helpers::relationships::relationship_names::scope_test_ctes;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the relationship names functions and classes.
pub fn register_relationship_names(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(scope_expected_model_names, module)?,
            wrap_pyfunction!(scope_test_ctes, module)?,
        ],
    )?;
    Ok(())
}
