//! Register the audits functions and classes.

use crate::planner_strategy::_helpers::audits::reads_outside_target_lineage;
use crate::planner_strategy::_helpers::audits::resolve_attachment_kind;
use crate::planner_strategy::_helpers::audits::resolve_effective_run_scope;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the audits functions and classes.
pub fn register_audits(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            resolve_attachment_kind,
            reads_outside_target_lineage,
            resolve_effective_run_scope
        ]
    );
    Ok(())
}
