//! `record_outcome`: what a completed node decides for the nodes downstream of it.

use crate::execution_graph::_helpers::hold_downstream::hold_downstream;
use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes};

/// Record how `node` ended and the nodes it newly holds back; each is held once, so work is bounded by edges. A node that already ended keeps its outcome and shields its own downstream, as a table a load finished before the load failed does.
pub fn record_outcome(
    graph: &ExecutionGraph,
    outcomes: Outcomes,
    node: &str,
    outcome: Outcome,
) -> (Outcomes, Vec<String>) {
    hold_downstream(graph, outcomes, (node, outcome))
}
