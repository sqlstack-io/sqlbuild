//! Register the ddl effects functions and classes.

use crate::sqltext::_helpers::ddl_effects::qualified_relation_name_key;
use crate::sqltext::_helpers::ddl_effects::relation_name_key;
use crate::sqltext::_helpers::ddl_effects::statement_metadata_effect;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the ddl effects functions and classes.
pub fn register_ddl_effects(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            statement_metadata_effect,
            relation_name_key,
            qualified_relation_name_key
        ]
    );
    Ok(())
}
