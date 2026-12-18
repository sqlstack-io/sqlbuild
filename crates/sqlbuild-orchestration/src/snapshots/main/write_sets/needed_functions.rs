//! A selection with the functions its nodes call, which every build of them plans.

use std::collections::BTreeSet;

use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::constants::{FUNCTION_NODE_KINDS, GRAPH_KINDS};
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `selection` with the functions its nodes call, and the functions those call, in the snapshot's SQL graph, each only where `allowed` holds it: the writers of the run it narrows, or the published selection of the job it refits. A build of the frozen nodes plans exactly the functions its selection holds, so a narrowed or refitted selection selects the ones its job built and leaves out the ones its job excluded, and the build writes only what its run froze. A function a model upstream of the selection calls is that model's, not the selection's. Python nodes, and the loaders and Python inputs published `deps` also name, are not in that graph, so the walk neither starts nor passes through them.
pub(crate) async fn needed_functions(
    store: &ControlStore,
    snapshot_id: Uuid,
    (selection, allowed): (&BTreeSet<String>, &BTreeSet<String>),
) -> Result<BTreeSet<String>, ControlError> {
    let nodes = snapshot_nodes(store, snapshot_id).await?;
    let in_graph = |key: &&str| GRAPH_KINDS.contains(&kind(key));
    let mut needed: BTreeSet<String> = selection.clone();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut pending: Vec<&str> = selection
        .iter()
        .map(String::as_str)
        .filter(in_graph)
        .collect();
    while let Some(key) = pending.pop() {
        if !seen.insert(key) {
            continue;
        }
        if let Some(deps) = nodes
            .get(key)
            .and_then(|node| node.definition.get("deps"))
            .and_then(Value::as_array)
        {
            for called in deps
                .iter()
                .filter_map(Value::as_str)
                .filter(|dep| FUNCTION_NODE_KINDS.contains(&kind(dep)))
            {
                if allowed.contains(called) {
                    needed.insert(called.to_owned());
                }
                pending.push(called);
            }
        }
    }
    Ok(needed)
}

/// The kind a node key names, before its colon.
fn kind(key: &str) -> &str {
    key.split_once(':').map_or("", |(kind, _)| kind)
}
