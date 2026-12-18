//! `downstream_edges`: dependency lists inverted into dependent lists.

use std::hash::Hash;

use crate::graph::models::OrderedEdges;

/// Inverted edges keyed in upstream order, then dependencies not keyed upstream; each list sorted.
#[must_use]
pub fn downstream_edges<K: Eq + Hash + Clone + Ord>(upstream: &[(K, Vec<K>)]) -> Vec<(K, Vec<K>)> {
    let mut inverted = OrderedEdges::default();
    for (key, _) in upstream {
        let _ = inverted.list(key);
    }
    for (key, deps) in upstream {
        for dep in deps {
            inverted.list(dep).push(key.clone());
        }
    }
    let mut entries = inverted.entries;
    for (_, keys) in &mut entries {
        keys.sort();
    }
    entries
}
