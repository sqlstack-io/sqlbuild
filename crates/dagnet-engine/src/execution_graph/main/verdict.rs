//! `verdict`: whether a node runs, given what has been recorded of its upstream nodes.

use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes, Verdict};

/// Whether `node` runs, is held back by an upstream outcome, or keeps its output as its join or gates decide.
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
    let succeeded = |node: usize| outcomes.ended[node] == Some(Outcome::Succeeded);
    if let Some(upstreams) = graph.any_of.get(&i)
        && !upstreams.iter().any(|&up| succeeded(up))
        && let Some(&kept) = upstreams
            .iter()
            .find(|&&up| outcomes.ended[up] == Some(Outcome::Kept))
    {
        return Verdict::Keep {
            root: graph.names[kept].clone(),
        };
    }
    let Some(gates) = graph.gates.get(&i) else {
        return Verdict::Run;
    };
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
