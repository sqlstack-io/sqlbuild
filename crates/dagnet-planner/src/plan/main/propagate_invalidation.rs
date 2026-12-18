//! `propagate_invalidation`: the changed nodes and every node downstream of them.

use crate::plan::models::Graph;

/// Whether each node is one of `changed` or downstream of one; indexes outside the graph are ignored.
#[must_use]
pub fn propagate_invalidation(graph: &Graph, changed: &[usize]) -> Vec<bool> {
    let mut invalidated: Vec<bool> = vec![false; graph.len()];
    let mut stack: Vec<usize> = changed
        .iter()
        .copied()
        .filter(|node| *node < graph.len())
        .collect();
    while let Some(node) = stack.pop() {
        if invalidated[node] {
            continue;
        }
        invalidated[node] = true;
        stack.extend(
            graph.downstream[node]
                .iter()
                .copied()
                .filter(|next| !invalidated[*next]),
        );
    }
    invalidated
}
