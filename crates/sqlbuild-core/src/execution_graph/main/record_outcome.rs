//! `record_outcome`: what a completed node decides for the nodes downstream of it.

use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes, SkipCause};

/// Record how `node` ended and the nodes it newly holds back; each is held once, so work is bounded by edges.
pub fn record_outcome(
    graph: &ExecutionGraph,
    mut outcomes: Outcomes,
    node: &str,
    outcome: Outcome,
) -> (Outcomes, Vec<String>) {
    let Some(&start) = graph.index.get(node) else {
        return (outcomes, Vec::new());
    };
    outcomes.ended[start] = Some(outcome);
    let (root, cause) = match outcome {
        Outcome::Succeeded | Outcome::Kept => return (outcomes, Vec::new()),
        Outcome::Failed => (start, SkipCause::Failed),
        Outcome::NotRun => outcomes.held[start].unwrap_or((start, SkipCause::NotRun)),
    };
    let mut newly: Vec<String> = Vec::new();
    let mut stack: Vec<usize> = graph.downstream[start].clone();
    if outcome == Outcome::Failed {
        stack.extend(graph.checks.get(&start).into_iter().flatten().copied());
    }
    while let Some(next) = stack.pop() {
        outcomes.visits += 1;
        if next == start || outcomes.held[next].is_some() {
            continue;
        }
        outcomes.held[next] = Some((root, cause));
        newly.push(graph.names[next].clone());
        stack.extend(graph.downstream[next].iter().copied());
    }
    (outcomes, newly)
}
