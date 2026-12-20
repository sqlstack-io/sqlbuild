//! Execution order over native keys, or the cycle that prevents one.

use dagnet_discovery::graph::main::dependency_order::dependency_order;
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::planner_identity::main::cycle_message::cycle_message;
use sqlbuild_analysis::planner_identity::models::GraphKey;
use std::collections::HashMap;

/// The execution order of `upstream`, smallest `(kind, name)` first, or the cycle that prevents one.
pub(crate) fn ordered_keys(
    upstream: &[(ObjectKey, Vec<ObjectKey>)],
    origins: &[((ObjectKey, ObjectKey), String)],
) -> Result<Vec<ObjectKey>, String> {
    dependency_order(upstream)
        .map_err(|cycle_keys| cycle_keys_message(&cycle_keys, upstream, origins))
}

/// The planner's message for the `cycle_keys`, ascending, that `upstream` cannot order, naming the injected edges between them.
pub(crate) fn cycle_keys_message(
    cycle_keys: &[ObjectKey],
    upstream: &[(ObjectKey, Vec<ObjectKey>)],
    origins: &[((ObjectKey, ObjectKey), String)],
) -> String {
    let edges: Vec<(GraphKey, Vec<GraphKey>)> = upstream
        .iter()
        .map(|(node, deps)| {
            (
                GraphKey::from(node),
                deps.iter().map(GraphKey::from).collect(),
            )
        })
        .collect();
    let origins: HashMap<(GraphKey, GraphKey), String> = origins
        .iter()
        .map(|((gated, read), origin)| {
            (
                (GraphKey::from(gated), GraphKey::from(read)),
                origin.clone(),
            )
        })
        .collect();
    let cycle_keys: Vec<GraphKey> = cycle_keys.iter().map(GraphKey::from).collect();
    cycle_message(&cycle_keys, (&edges, &origins))
}
