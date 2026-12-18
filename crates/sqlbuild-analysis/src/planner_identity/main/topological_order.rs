//! Stable dependency order with Kahn's algorithm, smallest `(kind, name)` first.

use std::collections::HashMap;

use dagnet_planner::plan::main::dependency_order::dependency_order;

use crate::planner_identity::_helpers::cycle_message::cycle_message;
use crate::planner_identity::models::GraphKey;

/// Every key in dependency order, or the dependency-cycle message naming the keys left over and the injected edges between them.
pub fn topological_order(
    upstream: &[(GraphKey, Vec<GraphKey>)],
    injected_edge_origins: &HashMap<(GraphKey, GraphKey), String>,
) -> Result<Vec<GraphKey>, String> {
    dependency_order(upstream)
        .map_err(|cycle_keys| cycle_message(&cycle_keys, (upstream, injected_edge_origins)))
}
