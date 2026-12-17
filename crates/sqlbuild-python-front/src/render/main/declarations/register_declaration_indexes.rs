//! Register the declaration indexes functions and classes.

use crate::render::main::declarations::public_declaration_indexes::public_declaration_indexes;
use crate::render::main::declarations::public_model_schema_index::public_model_schema_index;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the declaration indexes functions and classes.
pub fn register_declaration_indexes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [public_declaration_indexes, public_model_schema_index]
    );
    Ok(())
}
