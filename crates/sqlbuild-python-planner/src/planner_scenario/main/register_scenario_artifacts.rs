//! Register the scenario artifact and execution plan entry points.

use crate::planner_scenario::_helpers::artifacts::build_scenario_hash_index_entry;
use crate::planner_scenario::_helpers::artifacts::build_scenario_relation_map_entry;
use crate::planner_scenario::_helpers::execution::build_scenario_execution_plan_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the scenario artifact and execution plan entry points.
pub fn register_scenario_artifacts(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_scenario_execution_plan_entry,
            build_scenario_hash_index_entry,
            build_scenario_relation_map_entry,
        ]
    );
    Ok(())
}
