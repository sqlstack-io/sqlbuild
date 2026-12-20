//! The unselected nodes that pass the order of selected nodes through, and the wait counts they add.

use dagnet_discovery::graph::models::Graph;

/// How many of `nodes` are `counted`.
pub(crate) fn counted_count(nodes: &[usize], counted: &[bool]) -> usize {
    nodes.iter().filter(|node| counted[**node]).count()
}

/// The unselected nodes on a path of unselected nodes from one selected node to another.
pub(crate) fn pass_through(graph: &Graph, selected: &[bool]) -> Vec<bool> {
    let below = reached(&graph.downstream, selected);
    let above = reached(&graph.upstream, selected);
    below
        .iter()
        .zip(&above)
        .map(|(down, up)| *down && *up)
        .collect()
}

/// The unselected nodes `edges` reach from a selected node through unselected nodes only.
fn reached(edges: &[Vec<usize>], selected: &[bool]) -> Vec<bool> {
    let chosen = |node: usize| selected.get(node).copied().unwrap_or(false);
    let mut seen: Vec<bool> = vec![false; edges.len()];
    let mut stack: Vec<usize> = (0..edges.len())
        .filter(|node| chosen(*node))
        .flat_map(|node| edges[node].iter().copied())
        .collect();
    while let Some(node) = stack.pop() {
        if chosen(node) || seen[node] {
            continue;
        }
        seen[node] = true;
        stack.extend(edges[node].iter().copied());
    }
    seen
}
