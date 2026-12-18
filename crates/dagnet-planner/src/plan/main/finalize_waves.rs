//! `finalize_waves`: the selected nodes in dependency waves, as Python's `TopologicalSorter` hands them out.

use crate::plan::models::{Cycle, Graph};

/// Waves of the `selected` nodes, each ascending after the selected nodes it reads directly; as in SQLBuild's build scheduler, an unselected node between two selected ones does not order them, and a cycle errs with the nodes left over.
pub fn finalize_waves(graph: &Graph, selected: &[bool]) -> Result<Vec<Vec<usize>>, Cycle> {
    let chosen = |node: usize| selected.get(node).copied().unwrap_or(false);
    let mut pending: Vec<usize> = graph
        .upstream
        .iter()
        .map(|producers| selected_count(producers, selected))
        .collect();
    let mut ready: Vec<usize> = (0..graph.len())
        .filter(|node| chosen(*node) && pending[*node] == 0)
        .collect();
    let mut waves: Vec<Vec<usize>> = Vec::new();
    let mut scheduled: Vec<bool> = vec![false; graph.len()];
    while !ready.is_empty() {
        let mut next: Vec<usize> = Vec::new();
        for node in &ready {
            scheduled[*node] = true;
            for consumer in &graph.downstream[*node] {
                if !chosen(*consumer) {
                    continue;
                }
                pending[*consumer] -= 1;
                if pending[*consumer] == 0 {
                    next.push(*consumer);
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

/// How many of `nodes` are selected.
fn selected_count(nodes: &[usize], selected: &[bool]) -> usize {
    nodes
        .iter()
        .filter(|node| selected.get(**node).copied().unwrap_or(false))
        .count()
}
