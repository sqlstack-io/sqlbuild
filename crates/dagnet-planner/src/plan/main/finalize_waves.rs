//! `finalize_waves`: the selected nodes in dependency waves, waiting for selected nodes upstream through unselected ones.

use crate::plan::_helpers::pass_through::{counted_count, pass_through};
use crate::plan::models::Cycle;
use dagnet_discovery::graph::models::Graph;

/// Waves of the `selected` nodes, each ascending after the selected nodes upstream of it; an unselected node between two selected ones passes their order through, as SQLBuild's build scheduler does, and a cycle errs with the selected nodes left over.
pub fn finalize_waves(graph: &Graph, selected: &[bool]) -> Result<Vec<Vec<usize>>, Cycle> {
    let chosen = |node: usize| selected.get(node).copied().unwrap_or(false);
    let passing = pass_through(graph, selected);
    let counted: Vec<bool> = passing
        .iter()
        .enumerate()
        .map(|(node, passes)| *passes || chosen(node))
        .collect();
    let counts = |node: usize| counted[node];
    let mut pending: Vec<usize> = graph
        .upstream
        .iter()
        .map(|producers| counted_count(producers, &counted))
        .collect();
    let mut ready: Vec<usize> = (0..graph.len())
        .filter(|node| chosen(*node) && pending[*node] == 0)
        .collect();
    let mut waves: Vec<Vec<usize>> = Vec::new();
    let mut scheduled: Vec<bool> = vec![false; graph.len()];
    while !ready.is_empty() {
        let mut next: Vec<usize> = Vec::new();
        let mut ended: Vec<usize> = ready.clone();
        while let Some(node) = ended.pop() {
            scheduled[node] = true;
            for consumer in &graph.downstream[node] {
                if !counts(*consumer) {
                    continue;
                }
                pending[*consumer] -= 1;
                if pending[*consumer] > 0 {
                    continue;
                }
                if chosen(*consumer) {
                    next.push(*consumer);
                } else {
                    ended.push(*consumer);
                }
            }
        }
        next.sort_unstable();
        waves.push(std::mem::replace(&mut ready, next));
    }
    let unscheduled: Vec<usize> = (0..graph.len())
        .filter(|node| chosen(*node) && !scheduled[*node])
        .collect();
    if unscheduled.is_empty() {
        Ok(waves)
    } else {
        Err(Cycle { unscheduled })
    }
}
