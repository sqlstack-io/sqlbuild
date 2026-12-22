use crate::snapshots::models::SnapshotInput;
use std::collections::BTreeSet;
/// A node's published `deps`, which for a source name the load or loader that fills it.
pub(crate) fn upstream_keys<'a>(input: &'a SnapshotInput, key: &str) -> Vec<&'a str> {
    input
        .nodes
        .get(key)
        .and_then(|node| node.definition.get("deps"))
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .collect()
}

/// The selected nodes upstream of `start`, a node no member selects, through other such nodes.
pub(crate) fn selected_upstream(
    input: &SnapshotInput,
    selected: &BTreeSet<&str>,
    start: &str,
) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut pending: Vec<&str> = upstream_keys(input, start);
    while let Some(key) = pending.pop() {
        if !seen.insert(key) {
            continue;
        }
        if selected.contains(key) {
            found.insert(key.to_owned());
        } else {
            pending.extend(upstream_keys(input, key));
        }
    }
    found
}
