//! Register the binding catalog functions and classes.

use crate::analysis::_helpers::binding_catalog::schema_validations;
use crate::analysis::models::BindingCatalog;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the binding catalog functions and classes.
pub fn register_binding_catalog(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<BindingCatalog>()?;
    add_functions!(module, [schema_validations]);
    Ok(())
}
