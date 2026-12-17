//! Register the identities functions and classes.

use crate::planner_identity::_helpers::identities::build_direct_model_version_identities;
use crate::planner_identity::main::merge_recomputed_model_changes::merge_recomputed_model_changes;
use crate::planner_identity::main::register_staleness::build_stale_out_of_selection_warnings_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the identities functions and classes.
pub fn register_identities(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_stale_out_of_selection_warnings_keywords_entry,
            build_direct_model_version_identities,
            merge_recomputed_model_changes
        ]
    );
    Ok(())
}
