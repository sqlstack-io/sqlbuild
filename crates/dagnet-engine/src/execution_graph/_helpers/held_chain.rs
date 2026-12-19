//! `held_chain`: the nodes through which a node's root holds it back.

use std::collections::HashSet;

use crate::execution_graph::models::{ExecutionGraph, Outcomes};

/// The nodes from the root holding `node` back to `node`, each upstream of the next and held back by the same root; empty when nothing holds `node` back. A node another build ended stands next to its root, which it did not read here.
#[must_use]
pub(crate) fn held_chain(graph: &ExecutionGraph, outcomes: &Outcomes, node: &str) -> Vec<String> {
    let Some(&end) = graph.index.get(node) else {
        return Vec::new();
    };
    let Some((root, _)) = outcomes.held[end] else {
        return Vec::new();
    };
    let mut chain: Vec<usize> = vec![end];
    let mut seen: HashSet<usize> = HashSet::from([end]);
    let mut at: usize = end;
    while at != root {
        let next: Option<usize> = graph.upstream[at].iter().copied().find(|&up| {
            !seen.contains(&up)
                && (up == root || outcomes.held[up].is_some_and(|(held, _)| held == root))
        });
        let Some(up) = next else {
            chain.push(root);
            break;
        };
        seen.insert(up);
        chain.push(up);
        at = up;
    }
    chain
        .into_iter()
        .rev()
        .map(|index| graph.names[index].clone())
        .collect()
}
