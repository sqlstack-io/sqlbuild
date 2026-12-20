//! Each published node's direct upstream keys; reading them decides no node's outcome, which core's execution graph decides.

use std::collections::BTreeMap;

use serde_json::Value;
use sqlbuild_orchestration::snapshots::models::SnapshotNode;

use crate::project_snapshot::models::NativeOrchestrationSnapshot;

/// Each snapshot node's direct upstream node keys.
#[must_use]
pub fn published_upstream(snapshot: &NativeOrchestrationSnapshot) -> BTreeMap<String, Vec<String>> {
    node_upstream(&snapshot.input.nodes)
}

/// Each of `nodes`' direct upstream node keys, read from its published `deps`.
#[must_use]
pub fn node_upstream(nodes: &BTreeMap<String, SnapshotNode>) -> BTreeMap<String, Vec<String>> {
    let mut upstream: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (key, node) in nodes {
        let deps = node.definition.get("deps").and_then(Value::as_array);
        let deps = deps.into_iter().flatten().filter_map(Value::as_str);
        upstream.insert(key.clone(), deps.map(str::to_owned).collect());
    }
    upstream
}
