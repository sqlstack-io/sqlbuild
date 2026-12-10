//! `seed_outcomes`: how nodes another build ran ended, for a build that only reads them.

use crate::execution_graph::_helpers::hold_downstream::hold_downstream;
use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes};
use crate::execution_graph::types::Seed;

/// Record how `seeds` ended in another build, as one build of both would have: the nodes that built or kept their output first, so a root's hold stops at them as it stops at a node whose relation stands, then the rest in order, so the first root to reach a node is its root. A not-run node keeps the root another build named when this graph holds it.
pub fn seed_outcomes<'a>(
    graph: &ExecutionGraph,
    mut outcomes: Outcomes,
    seeds: impl IntoIterator<Item = Seed<'a>>,
) -> Outcomes {
    let (standing, holding): (Vec<Seed<'a>>, Vec<Seed<'a>>) = seeds
        .into_iter()
        .partition(|(_, outcome, _)| matches!(outcome, Outcome::Succeeded | Outcome::Kept));
    for (node, outcome, held_by) in standing.into_iter().chain(holding) {
        if let (Some(&start), Some((root, cause))) = (graph.index.get(node), held_by)
            && let Some(&root) = graph.index.get(root)
            && root != start
            && outcome == Outcome::NotRun
        {
            outcomes.held[start] = Some((root, cause));
        }
        outcomes = hold_downstream(graph, outcomes, (node, outcome), true).0;
    }
    outcomes
}
