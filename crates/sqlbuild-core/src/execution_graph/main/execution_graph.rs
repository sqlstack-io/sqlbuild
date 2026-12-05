//! `execution_graph`: the graph over a build's nodes and the edges between them.

use std::collections::HashMap;

use crate::execution_graph::models::ExecutionGraph;

/// A graph over `nodes` with each `(upstream, downstream)` edge between two of them, a repeat counted
/// once; each `(test, node)` check, and each `(node, gate, frontier)` gate of a node on its upstreams.
#[must_use]
pub fn execution_graph(
    nodes: impl IntoIterator<Item = String>,
    edges: impl IntoIterator<Item = (String, String)>,
    checks: impl IntoIterator<Item = (String, String)>,
    gates: impl IntoIterator<Item = (String, String, bool)>,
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
    let mut checked: HashMap<usize, Vec<usize>> = HashMap::new();
    for (test, node) in checks {
        if let (Some(&test), Some(&node)) = (index.get(&test), index.get(&node)) {
            let nodes: &mut Vec<usize> = checked.entry(test).or_default();
            if !nodes.contains(&node) {
                nodes.push(node);
                count += 1;
            }
        }
    }
    let mut gated: HashMap<usize, Vec<(usize, bool)>> = HashMap::new();
    for (node, gate, frontier) in gates {
        if let (Some(&node), Some(&gate)) = (index.get(&node), index.get(&gate)) {
            gated.entry(node).or_default().push((gate, frontier));
        }
    }
    ExecutionGraph {
        names,
        index,
        downstream,
        checks: checked,
        gates: gated,
        edges: count,
    }
}
