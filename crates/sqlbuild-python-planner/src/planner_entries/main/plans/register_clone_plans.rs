//! Register the clone plans functions and classes.

use crate::planner_entries::_helpers::plans::clone_plans::resolve_clone_boundary;
use crate::planner_entries::_helpers::plans::clone_plans::resolve_skipped_view_chain;
use crate::planner_entries::_helpers::plans::command_plans::build_seed_command_plan_binding;
use crate::planner_entries::_helpers::plans::command_plans::build_test_command_plan_keywords_entry;
use crate::planner_entries::_helpers::plans::command_plans::read_selected_seed_fingerprints;
use crate::planner_entries::_helpers::plans::command_plans::resolve_static_relation_context;
use crate::planner_entries::_helpers::plans::execution_plan::build_execution_plan_keywords_entry;
use crate::planner_entries::main::plans::build_audit_command_plan::build_audit_command_plan;
use crate::planner_entries::main::plans::resolve_static_command_scope::resolve_static_command_scope;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the clone plans functions and classes.
pub fn register_clone_plans(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_audit_command_plan, module)?,
            wrap_pyfunction!(build_execution_plan_keywords_entry, module)?,
            wrap_pyfunction!(build_seed_command_plan_binding, module)?,
            wrap_pyfunction!(build_test_command_plan_keywords_entry, module)?,
            wrap_pyfunction!(read_selected_seed_fingerprints, module)?,
            wrap_pyfunction!(resolve_static_command_scope, module)?,
            wrap_pyfunction!(resolve_static_relation_context, module)?,
            wrap_pyfunction!(resolve_clone_boundary, module)?,
            wrap_pyfunction!(resolve_skipped_view_chain, module)?,
        ],
    )?;
    Ok(())
}
