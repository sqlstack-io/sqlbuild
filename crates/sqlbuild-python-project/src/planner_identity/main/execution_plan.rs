//! Stage 1 plan of the native execution graph: its order and each node's readers.

use crate::planner_identity::_helpers::execution::cycle_keys_message;
use crate::planner_identity::_helpers::graph::planner_input_error;
use dagnet_planner::plan::main::core_plan::core_plan;
use dagnet_planner::plan::models::CorePlan;
use pyo3::prelude::{PyResult, Python};
use sqlbuild_analysis::assembly::project::types::ObjectKey;

/// The core plan of `upstream`; a cycle fails with the planner's cycle message and its injected edges.
pub fn execution_plan(
    py: Python<'_>,
    upstream: &[(ObjectKey, Vec<ObjectKey>)],
    origins: &[((ObjectKey, ObjectKey), String)],
) -> PyResult<CorePlan<ObjectKey>> {
    core_plan(upstream).map_err(|cycle_keys| {
        planner_input_error(py, cycle_keys_message(&cycle_keys, upstream, origins))
    })
}
