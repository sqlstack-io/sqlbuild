//! Compare expected node fingerprints with the last recorded versions.

use std::collections::HashSet;
use std::hash::Hash;

/// Nodes with a known expected version and no matching prior version.
pub fn changed_fingerprints<K: Eq + Hash, V: Eq>(versions: Vec<(K, V, Option<V>)>) -> HashSet<K> {
    versions
        .into_iter()
        .filter_map(|(key, expected, recorded)| (Some(expected) != recorded).then_some(key))
        .collect()
}
