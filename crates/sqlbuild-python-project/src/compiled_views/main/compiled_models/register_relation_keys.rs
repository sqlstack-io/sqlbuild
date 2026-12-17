//! Register the relation keys functions and classes.

use crate::compiled_views::_helpers::compiled_models::relation_keys::compiled_relation_keys;
use crate::compiled_views::_helpers::compiled_models::relation_keys::declared_relation_keys;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the relation keys functions and classes.
pub fn register_relation_keys(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [declared_relation_keys, compiled_relation_keys]);
    Ok(())
}
