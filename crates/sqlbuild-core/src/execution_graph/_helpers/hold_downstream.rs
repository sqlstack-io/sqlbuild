//! `hold_downstream`: the walk that holds back the nodes downstream of one that ended.

use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes, SkipCause};

/// Record how `node` ended and the nodes it newly holds back; with `stop_at_ended` the walk also stops at nodes that already ended, as nodes another build ran do.
pub(crate) fn hold_downstream(
    graph: &ExecutionGraph,
    mut outcomes: Outcomes,
    (node, outcome): (&str, Outcome),
    stop_at_ended: bool,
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
        if next == start
            || outcomes.held[next].is_some()
            || (stop_at_ended && outcomes.ended[next].is_some())
        {
            continue;
        }
        outcomes.held[next] = Some((root, cause));
        newly.push(graph.names[next].clone());
        stack.extend(graph.downstream[next].iter().copied());
    }
    (outcomes, newly)
}
