//! Register the strategy functions and classes.

use crate::planner_strategy::_helpers::strategy::build_model_warnings;
use crate::planner_strategy::_helpers::strategy::resolve_schema_actions;
use crate::planner_strategy::main::strategy::materialization_of::materialization_of;
use crate::planner_strategy::main::strategy::resolve_model_plan_action::resolve_model_plan_action;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the strategy functions and classes.
pub fn register_strategy(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            materialization_of,
            resolve_model_plan_action,
            resolve_schema_actions,
            build_model_warnings
        ]
    );
    Ok(())
}
