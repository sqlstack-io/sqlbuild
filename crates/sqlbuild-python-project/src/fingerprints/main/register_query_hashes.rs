//! Register the query hashes functions and classes.

use crate::fingerprints::_helpers::query_hashes::compute_function_definition_hash;
use crate::fingerprints::_helpers::query_hashes::normalize_query_sql;
use crate::fingerprints::main::compute_query_hash::compute_query_hash;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the query hashes functions and classes.
pub fn register_query_hashes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            compute_query_hash,
            compute_function_definition_hash,
            normalize_query_sql
        ]
    );
    Ok(())
}
