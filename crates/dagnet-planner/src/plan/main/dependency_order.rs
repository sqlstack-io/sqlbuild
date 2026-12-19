//! `dependency_order`: every key in dependency order with Kahn's algorithm, smallest ready key first.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};
use std::hash::Hash;

use dagnet_discovery::graph::main::kahn_order::kahn_order;

use crate::plan::_helpers::dependency_counts::{DependencyCounts, dependency_counts};

/// Every key `upstream` names in dependency order, counting each upstream entry once per entry, or the keys a cycle leaves unordered, ascending.
pub fn dependency_order<K: Clone + Eq + Hash + Ord>(
    upstream: &[(K, Vec<K>)],
) -> Result<Vec<K>, Vec<K>> {
    let DependencyCounts {
        node_keys,
        indegree,
        downstream,
    } = dependency_counts(upstream);
    let ordered: Vec<&K> = kahn_order(
        (node_keys.iter().copied(), indegree),
        BinaryHeap::<Reverse<&K>>::new(),
        |current| downstream.get(*current).cloned().unwrap_or_default(),
    );
    if ordered.len() == node_keys.len() {
        return Ok(ordered.into_iter().cloned().collect());
    }
    let ordered: HashSet<&K> = ordered.into_iter().collect();
    let mut left: Vec<K> = node_keys
        .into_iter()
        .filter(|key| !ordered.contains(key))
        .cloned()
        .collect();
    left.sort();
    Err(left)
}
