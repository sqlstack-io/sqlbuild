//! What a node's retry while its run goes on would build, and what that reads.

use std::collections::{BTreeMap, BTreeSet};

use crate::runs::_helpers::requests::past_runs::blocked_nodes;
use crate::runs::constants::LOADER_KEY_PREFIX;
use crate::runs::models::RunRequest;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The nodes of `source` downstream of its failed node `failed`, and the other selected nodes they read. A loader runs as the selected sources that list it and never as a node of its own, so a node that reads a loader reads those sources and what the loader reads.
pub(crate) async fn retry_reads(
    store: &ControlStore,
    source: &RunRequest,
    failed: &str,
) -> Result<(BTreeSet<String>, BTreeSet<String>), ControlError> {
    let snapshot = snapshot_nodes(store, source.snapshot_id).await?;
    let nodes = BTreeSet::from([failed.to_owned()]);
    let downstream = blocked_nodes(&snapshot, None, (&nodes, &source.selection));
    let deps = |key: &str| -> Vec<&str> {
        snapshot
            .get(key)
            .and_then(|node| node.definition.get("deps"))
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .collect()
    };
    let mut runs_as: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for selected in &source.selection {
        for dependency in deps(selected) {
            if dependency.starts_with(LOADER_KEY_PREFIX) {
                runs_as.entry(dependency).or_default().push(selected);
            }
        }
    }
    let reads = |key: &str| -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let mut pending: Vec<&str> = deps(key);
        while let Some(dependency) = pending.pop() {
            if source.selection.contains(dependency) {
                found.push(dependency.to_owned());
            } else if dependency.starts_with(LOADER_KEY_PREFIX) {
                found.extend(
                    runs_as
                        .get(dependency)
                        .into_iter()
                        .flatten()
                        .map(|selected| (*selected).to_owned()),
                );
                pending.extend(deps(dependency));
            }
        }
        found
    };
    let others: BTreeSet<String> = downstream
        .iter()
        .flat_map(|key| reads(key))
        .filter(|key| key != failed && !downstream.contains(key))
        .collect();
    Ok((downstream, others))
}
