//! `propagate_invalidation`: the changed nodes and every node downstream of them.

use std::collections::HashSet;

use dagnet_discovery::graph::models::Graph;

/// The `changed` nodes and every node downstream of one, ascending; indexes outside the graph are ignored, and the walk visits only the nodes it reaches.
#[must_use]
pub fn propagate_invalidation(graph: &Graph, changed: &[usize]) -> Vec<usize> {
    let mut invalidated: HashSet<usize> = HashSet::new();
    let mut stack: Vec<usize> = changed
        .iter()
        .copied()
        .filter(|node| *node < graph.len())
        .collect();
    while let Some(node) = stack.pop() {
        if invalidated.insert(node) {
            stack.extend(
                graph.downstream[node]
                    .iter()
                    .copied()
                    .filter(|next| !invalidated.contains(next)),
            );
        }
    }
    let mut nodes: Vec<usize> = invalidated.into_iter().collect();
    nodes.sort_unstable();
    nodes
}
