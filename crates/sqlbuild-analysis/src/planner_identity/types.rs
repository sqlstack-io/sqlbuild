//! Planner identity type aliases.

use std::collections::HashMap;

use dagnet_planner::planner_identity::models::GraphKey;

/// Upstream edges and the origins of injected edges.
pub type CycleEdges<'a> = (
    &'a [(GraphKey, Vec<GraphKey>)],
    &'a HashMap<(GraphKey, GraphKey), String>,
);
