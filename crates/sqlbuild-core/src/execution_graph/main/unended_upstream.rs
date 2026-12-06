//! `unended_upstream`: the upstream a node that never became ready still waits on.

use crate::execution_graph::models::{ExecutionGraph, Outcomes};

/// The first upstream of the any-of node `node` that `within` accepts and that has not ended.
#[must_use]
pub fn unended_upstream(
    graph: &ExecutionGraph,
    outcomes: &Outcomes,
    node: &str,
    within: impl Fn(&str) -> bool,
) -> Option<String> {
    let i: usize = *graph.index.get(node)?;
    graph
        .any_of
        .get(&i)?
        .iter()
        .find(|&&up| outcomes.ended[up].is_none() && within(&graph.names[up]))
        .map(|&up| graph.names[up].clone())
}
