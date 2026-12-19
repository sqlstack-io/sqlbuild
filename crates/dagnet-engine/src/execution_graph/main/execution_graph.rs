//! `execution_graph`: the graph over a build's nodes and the edges between them.

use std::collections::{HashMap, HashSet};

use crate::execution_graph::models::ExecutionGraph;

/// A graph over `nodes`: its distinct edges, `(test, node)` checks, `(node, gate, frontier)` gates and `any_of` joins.
#[must_use]
pub fn execution_graph(
    nodes: impl IntoIterator<Item = String>,
    edges: impl IntoIterator<Item = (String, String)>,
    (checks, gates): (
        impl IntoIterator<Item = (String, String)>,
        impl IntoIterator<Item = (String, String, bool)>,
    ),
    any_of: impl IntoIterator<Item = String>,
) -> ExecutionGraph {
    let mut names: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for name in nodes {
        if !index.contains_key(&name) {
            index.insert(name.clone(), names.len());
            names.push(name);
        }
    }
    let mut any_of_upstreams: HashMap<usize, Vec<usize>> = HashMap::new();
    for name in any_of {
        if let Some(&node) = index.get(&name) {
            any_of_upstreams.entry(node).or_default();
        }
    }
    let mut downstream: Vec<Vec<usize>> = vec![Vec::new(); names.len()];
    let mut upstream: Vec<Vec<usize>> = vec![Vec::new(); names.len()];
    let mut count: usize = 0;
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for (up, down) in edges {
        if let (Some(&up), Some(&down)) = (index.get(&up), index.get(&down))
            && up != down
            && seen.insert((up, down))
        {
            downstream[up].push(down);
            upstream[down].push(up);
            if let Some(upstreams) = any_of_upstreams.get_mut(&down) {
                upstreams.push(up);
            }
            count += 1;
        }
    }
    seen.clear();
    let mut checked: HashMap<usize, Vec<usize>> = HashMap::new();
    for (test, node) in checks {
        if let (Some(&test), Some(&node)) = (index.get(&test), index.get(&node))
            && seen.insert((test, node))
        {
            checked.entry(test).or_default().push(node);
            count += 1;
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
        upstream,
        checks: checked,
        gates: gated,
        any_of: any_of_upstreams,
        edges: count,
    }
}
