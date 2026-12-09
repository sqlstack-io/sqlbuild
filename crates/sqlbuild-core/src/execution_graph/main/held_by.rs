//! `held_by`: the nodes a chosen root holds back, with the chain from it.

use crate::execution_graph::_helpers::held_chain::held_chain;
use crate::execution_graph::main::verdict::verdict;
use crate::execution_graph::models::{ExecutionGraph, Outcomes, Verdict};

/// Each of `nodes` held back by a root `is_root` accepts, with that root and the chain from it, in node order.
#[must_use]
pub fn held_by<'a>(
    graph: &ExecutionGraph,
    outcomes: &Outcomes,
    nodes: impl IntoIterator<Item = &'a str>,
    is_root: impl Fn(&str) -> bool,
) -> Vec<(String, String, Vec<String>)> {
    let mut held: Vec<(String, String, Vec<String>)> = nodes
        .into_iter()
        .filter_map(|node| match verdict(graph, outcomes, node) {
            Verdict::Skip { root, .. } if is_root(&root) => {
                Some((node.to_owned(), root, held_chain(graph, outcomes, node)))
            }
            _ => None,
        })
        .collect();
    held.sort();
    held.dedup_by(|left, right| left.0 == right.0);
    held
}
