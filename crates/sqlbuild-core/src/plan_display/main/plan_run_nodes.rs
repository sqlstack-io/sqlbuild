//! Every node a plan runs, once each, by why it runs, from the same rows the plan's Will run counts.

use std::collections::HashSet;

use serde_json::Value;

use crate::plan_display::_helpers::plan_pages::{PlanRows, row_node_key};
use crate::plan_display::constants::RUN_SECTIONS;
use crate::plan_display::models::PlanRunNodes;

/// The plan document's running nodes in their lists: never built, then loads, Python nodes, changed and downstream.
pub fn plan_run_nodes(document: &Value) -> PlanRunNodes {
    let plan: PlanRows<'_> = PlanRows::new(document);
    let mut seen: HashSet<String> = HashSet::new();
    let mut nodes: PlanRunNodes = PlanRunNodes::default();
    for (group, sections) in RUN_SECTIONS {
        for (section, row) in sections
            .iter()
            .flat_map(|section| plan.rows(*section).into_iter().map(|row| (*section, row)))
        {
            let key: String = row_node_key(section, row);
            if seen.insert(key.clone()) {
                let downstream: bool = plan.runs_downstream(&key);
                nodes.list(group, downstream).push(key);
            }
        }
    }
    nodes
}
