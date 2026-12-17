//! Register the metadata functions and classes.

use crate::planner_identity::_helpers::metadata::build_version_identity_metadata_json;
use crate::planner_identity::_helpers::metadata::declared_columns_hash;
use crate::planner_identity::main::build_compiled_function_fingerprint_sql::build_compiled_function_fingerprint_sql;
use crate::planner_identity::main::build_function_local_hashes::build_function_local_hashes;
use crate::planner_identity::main::build_model_version_identity_metadata_json::build_model_version_identity_metadata_json;
use crate::planner_identity::main::build_seed_identity::build_seed_identity;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the metadata functions and classes.
pub fn register_metadata(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_version_identity_metadata_json,
            build_model_version_identity_metadata_json,
            declared_columns_hash,
            build_function_local_hashes,
            build_compiled_function_fingerprint_sql,
            build_seed_identity
        ]
    );
    Ok(())
}
