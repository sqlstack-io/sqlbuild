use crate::execution_graph::main::execution_graph::execution_graph;
use crate::execution_graph::models::{ExecutionGraph, Join, SkipCause, Verdict};

fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

/// A graph over every node the edges, checks and gates name.
pub(super) fn graph(
    edges: &[(&str, &str)],
    checks: &[(&str, &str)],
    gates: &[(&str, &str, bool)],
) -> ExecutionGraph {
    let mut nodes: Vec<String> = Vec::new();
    for (a, b) in edges.iter().chain(checks) {
        nodes.extend([(*a).to_owned(), (*b).to_owned()]);
    }
    for (node, gate, _) in gates {
        nodes.extend([(*node).to_owned(), (*gate).to_owned()]);
    }
    let gates = gates
        .iter()
        .map(|(n, g, f)| ((*n).to_owned(), (*g).to_owned(), *f));
    execution_graph(nodes, owned(edges), (owned(checks), gates), Vec::new())
}

/// The verdict that holds a node back for `root`.
pub(super) fn skip(root: &str, cause: SkipCause) -> Verdict {
    Verdict::Skip {
        root: root.to_owned(),
        cause,
    }
}

/// A layered graph, `width` nodes per layer, each reading two nodes of the layer above.
pub(super) fn layered(width: usize, layers: usize) -> ExecutionGraph {
    let name = |layer: usize, i: usize| format!("n{layer}_{i}");
    let nodes: Vec<String> = (0..layers)
        .flat_map(|l| (0..width).map(move |i| name(l, i)))
        .collect();
    let edges = (1..layers).flat_map(|l| {
        (0..width).flat_map(move |i| {
            [
                (name(l - 1, i), name(l, i)),
                (name(l - 1, (i + 1) % width), name(l, i)),
            ]
        })
    });
    execution_graph(
        nodes,
        edges.collect::<Vec<_>>(),
        (Vec::new(), Vec::new()),
        Vec::new(),
    )
}

/// A node `node` joining any of `upstreams`, each read by an edge.
pub(super) fn any_of(node: &str, upstreams: &[&str]) -> ExecutionGraph {
    let mut nodes: Vec<String> = upstreams.iter().map(|up| (*up).to_owned()).collect();
    nodes.push(node.to_owned());
    let edges: Vec<(String, String)> = upstreams
        .iter()
        .map(|up| ((*up).to_owned(), node.to_owned()))
        .collect();
    execution_graph(
        nodes,
        edges,
        (Vec::new(), Vec::new()),
        [(node.to_owned(), Join::AnyOf)],
    )
}
