//! Register the strategy functions and classes.

use crate::planner_strategy::_helpers::strategy::build_model_warnings;
use crate::planner_strategy::_helpers::strategy::resolve_schema_actions;
use crate::planner_strategy::main::strategy::materialization_of::materialization_of;
use crate::planner_strategy::main::strategy::resolve_model_plan_action::resolve_model_plan_action;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the strategy functions and classes.
pub fn register_strategy(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(materialization_of, module)?,
            wrap_pyfunction!(resolve_model_plan_action, module)?,
            wrap_pyfunction!(resolve_schema_actions, module)?,
            wrap_pyfunction!(build_model_warnings, module)?,
        ],
    )?;
    Ok(())
}
