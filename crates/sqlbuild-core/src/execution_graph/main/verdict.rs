//! `verdict`: whether a node runs, given what has been recorded of its upstream nodes.

use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes, Verdict};

/// Whether `node` runs: not when a recorded outcome upstream held it back, and not when its gates
/// say what it last produced stands: no frontier gate succeeded and some gate did not.
#[must_use]
pub fn verdict(graph: &ExecutionGraph, outcomes: &Outcomes, node: &str) -> Verdict {
    let Some(&i) = graph.index.get(node) else {
        return Verdict::Run;
    };
    if let Some((root, cause)) = outcomes.held[i] {
        return Verdict::Skip {
            root: graph.names[root].clone(),
            cause,
        };
    }
    let Some(gates) = graph.gates.get(&i) else {
        return Verdict::Run;
    };
    let succeeded = |gate: usize| outcomes.ended[gate] == Some(Outcome::Succeeded);
    if gates
        .iter()
        .any(|&(gate, frontier)| frontier && succeeded(gate))
    {
        return Verdict::Run;
    }
    match gates.iter().find(|&&(gate, _)| !succeeded(gate)) {
        Some(&(gate, _)) => Verdict::Keep {
            root: graph.names[gate].clone(),
        },
        None => Verdict::Run,
    }
}
