//! `because_of`: the upstream node a node that does not run read its verdict from.

use crate::execution_graph::main::verdict::verdict;
use crate::execution_graph::models::{ExecutionGraph, Outcomes, Verdict};

/// The direct upstream of `node` that held it back, or whose kept output it keeps; none when `node` runs. A held node names the first upstream that is its root or held by the same root, or the root itself when another build ended the node between them.
#[must_use]
pub fn because_of(graph: &ExecutionGraph, outcomes: &Outcomes, node: &str) -> Option<String> {
    match verdict(graph, outcomes, node) {
        Verdict::Run => None,
        Verdict::Keep { root } => Some(root),
        Verdict::Skip { root, .. } => {
            let i: usize = *graph.index.get(node)?;
            let (held, _) = outcomes.held[i]?;
            let read: Option<usize> = graph.upstream[i]
                .iter()
                .copied()
                .find(|&up| up == held || outcomes.held[up].is_some_and(|(by, _)| by == held));
            Some(read.map_or(root, |up| graph.names[up].clone()))
        }
    }
}
