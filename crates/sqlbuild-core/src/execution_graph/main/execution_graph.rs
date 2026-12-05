//! `execution_graph`: the graph over a build's nodes and the edges between them.

use std::collections::HashMap;

use crate::execution_graph::models::ExecutionGraph;

/// A graph over `nodes` with each `(upstream, downstream)` edge between two of them, a repeat counted once.
#[must_use]
pub fn execution_graph(
    nodes: impl IntoIterator<Item = String>,
    edges: impl IntoIterator<Item = (String, String)>,
) -> ExecutionGraph {
    let mut names: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for name in nodes {
        if !index.contains_key(&name) {
            index.insert(name.clone(), names.len());
            names.push(name);
        }
    }
    let mut downstream: Vec<Vec<usize>> = vec![Vec::new(); names.len()];
    let mut count: usize = 0;
    for (up, down) in edges {
        if let (Some(&up), Some(&down)) = (index.get(&up), index.get(&down))
            && up != down
            && !downstream[up].contains(&down)
        {
            downstream[up].push(down);
            count += 1;
        }
    }
    ExecutionGraph { names, index, downstream, edges: count }
}
