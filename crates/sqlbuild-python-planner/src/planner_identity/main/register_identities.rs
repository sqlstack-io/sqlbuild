//! Register the identities functions and classes.

use crate::planner_identity::_helpers::identities::build_direct_model_version_identities;
use crate::planner_identity::main::merge_recomputed_model_changes::merge_recomputed_model_changes;
use crate::planner_identity::main::register_staleness::build_stale_out_of_selection_warnings_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the identities functions and classes.
pub fn register_identities(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_stale_out_of_selection_warnings_keywords_entry, module)?,
            wrap_pyfunction!(build_direct_model_version_identities, module)?,
            wrap_pyfunction!(merge_recomputed_model_changes, module)?,
        ],
    )?;
    Ok(())
}
