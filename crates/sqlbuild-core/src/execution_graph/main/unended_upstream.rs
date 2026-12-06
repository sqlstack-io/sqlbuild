//! `unended_upstream`: the upstream a node that never became ready still waits on.

use crate::execution_graph::models::{ExecutionGraph, Outcomes};

/// The first upstream of the any-of node `node` that never ended, so `node` never became ready.
#[must_use]
pub fn unended_upstream(graph: &ExecutionGraph, outcomes: &Outcomes, node: &str) -> Option<String> {
    let i: usize = *graph.index.get(node)?;
    graph
        .any_of
        .get(&i)?
        .iter()
        .find(|&&up| outcomes.ended[up].is_none())
        .map(|&up| graph.names[up].clone())
}
