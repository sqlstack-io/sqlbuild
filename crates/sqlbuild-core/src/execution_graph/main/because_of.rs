//! `because_of`: the upstream node a node that does not run read its verdict from.

use crate::execution_graph::_helpers::held_chain::held_chain;
use crate::execution_graph::main::verdict::verdict;
use crate::execution_graph::models::{ExecutionGraph, Outcomes, Verdict};

/// The direct upstream of `node` that held it back, or whose kept output it keeps; none when `node` runs or is itself where its skip started.
#[must_use]
pub fn because_of(graph: &ExecutionGraph, outcomes: &Outcomes, node: &str) -> Option<String> {
    match verdict(graph, outcomes, node) {
        Verdict::Run => None,
        Verdict::Keep { root } => Some(root),
        Verdict::Skip { .. } => {
            let mut chain: Vec<String> = held_chain(graph, outcomes, node);
            chain.pop();
            chain.pop()
        }
    }
}
