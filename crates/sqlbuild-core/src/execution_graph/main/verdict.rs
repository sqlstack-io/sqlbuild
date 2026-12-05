//! `verdict`: whether a node runs, given what has been recorded of its upstream nodes.

use crate::execution_graph::models::{ExecutionGraph, Outcomes, Verdict};

/// Whether `node` runs: it does unless a recorded outcome upstream of it held it back.
#[must_use]
pub fn verdict(graph: &ExecutionGraph, outcomes: &Outcomes, node: &str) -> Verdict {
    match graph.index.get(node).and_then(|&i| outcomes.held[i]) {
        None => Verdict::Run,
        Some((root, cause)) => Verdict::Skip { root: graph.names[root].clone(), cause },
    }
}
