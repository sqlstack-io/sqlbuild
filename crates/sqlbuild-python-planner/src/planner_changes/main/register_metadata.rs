//! Register the metadata functions and classes.

use crate::planner_changes::_helpers::metadata::version_identity_metadata_payload;
use crate::planner_changes::_helpers::metadata::with_declared_columns_hash;
use crate::planner_changes::main::without_comments_hash::without_comments_hash;
use crate::planner_changes::main::without_declared_columns_hash::without_declared_columns_hash;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the metadata functions and classes.
pub fn register_metadata(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(version_identity_metadata_payload, module)?,
            wrap_pyfunction!(with_declared_columns_hash, module)?,
            wrap_pyfunction!(without_comments_hash, module)?,
            wrap_pyfunction!(without_declared_columns_hash, module)?,
        ],
    )?;
    Ok(())
}
