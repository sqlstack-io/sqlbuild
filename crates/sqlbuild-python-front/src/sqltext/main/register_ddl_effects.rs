//! Register the ddl effects functions and classes.

use crate::sqltext::_helpers::ddl_effects::qualified_relation_name_key;
use crate::sqltext::_helpers::ddl_effects::relation_name_key;
use crate::sqltext::_helpers::ddl_effects::statement_metadata_effect;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the ddl effects functions and classes.
pub fn register_ddl_effects(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(statement_metadata_effect, module)?,
            wrap_pyfunction!(relation_name_key, module)?,
            wrap_pyfunction!(qualified_relation_name_key, module)?,
        ],
    )?;
    Ok(())
}
