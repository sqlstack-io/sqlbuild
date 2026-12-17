//! Register the audits functions and classes.

use crate::planner_strategy::_helpers::audits::reads_outside_target_lineage;
use crate::planner_strategy::_helpers::audits::resolve_attachment_kind;
use crate::planner_strategy::_helpers::audits::resolve_effective_run_scope;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the audits functions and classes.
pub fn register_audits(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(resolve_attachment_kind, module)?,
            wrap_pyfunction!(reads_outside_target_lineage, module)?,
            wrap_pyfunction!(resolve_effective_run_scope, module)?,
        ],
    )?;
    Ok(())
}
