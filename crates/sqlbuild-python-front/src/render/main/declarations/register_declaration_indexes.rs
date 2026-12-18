//! Register the declaration indexes functions and classes.

use crate::render::main::declarations::public_declaration_indexes::public_declaration_indexes;
use crate::render::main::declarations::public_model_schema_index::public_model_schema_index;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the declaration indexes functions and classes.
pub fn register_declaration_indexes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(public_declaration_indexes, module)?,
            wrap_pyfunction!(public_model_schema_index, module)?,
        ],
    )?;
    Ok(())
}
