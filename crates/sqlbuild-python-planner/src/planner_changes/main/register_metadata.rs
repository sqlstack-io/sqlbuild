//! Register the metadata functions and classes.

use crate::planner_changes::_helpers::metadata::version_identity_metadata_payload;
use crate::planner_changes::_helpers::metadata::with_declared_columns_hash;
use crate::planner_changes::main::without_comments_hash::without_comments_hash;
use crate::planner_changes::main::without_declared_columns_hash::without_declared_columns_hash;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the metadata functions and classes.
pub fn register_metadata(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            version_identity_metadata_payload,
            with_declared_columns_hash,
            without_comments_hash,
            without_declared_columns_hash
        ]
    );
    Ok(())
}
