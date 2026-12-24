//! Bounded metadata projection; it never includes SQL, sampled rows or captured output.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use dagnet_server::runs::models::RunEdgeRecord;
use crate::runs::constants::LOADER_KEY_PREFIX;
use crate::runs::models::{RunFamily, RunListing, RunNodeChanges, RunNodeRecord, SqlRunHost};
use crate::snapshots::constants::SOURCE_NODE_KIND;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::models::SnapshotNode;
use dagnet_server::runs::types::RunsListing;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Newest first after an optional cursor, optionally only the runs with a row for one node, or the queue in claim order with each run's queue state.
pub(crate) async fn list_runs_in(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
    listing: RunsListing,
) -> Result<(ControlTransaction, RunListing), ControlError> {
    let (transaction, (runs, unreadable)) =
        dagnet_server::runs::main::lifecycle::list_runs_in::list_runs_in::<SqlRunHost>(
            transaction,
            scope,
            listing,
        )
        .await?;
    Ok((transaction, RunListing { runs, unreadable }))
}

/// A run and the runs its page shows beside it, changed since `since`; `None` when the run is not in this location and target.
pub(crate) async fn run_family_in(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
    run: (Uuid, Option<i64>),
) -> Result<(ControlTransaction, Option<RunFamily>), ControlError> {
    let (transaction, page) = dagnet_server::runs::main::lifecycle::run_family_in::run_family_in::<
        SqlRunHost,
    >(transaction, scope, run)
    .await?;
    Ok((
        transaction,
        page.map(|page| RunFamily {
            version: page.version,
            full: page.full,
            run_ids: page.run_ids,
            runs: page.runs,
        }),
    ))
}

/// The run's nodes, each with the materialization its snapshot gave it when the run was queued and, when a missing secret stopped it, that message.
pub(crate) async fn run_nodes_in(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<RunNodeRecord>), ControlError> {
    dagnet_server::runs::main::lifecycle::run_nodes_in::run_nodes_in::<SqlRunHost>(
        transaction,
        run_id,
    )
    .await
}

/// The nodes of the run and of each of its member runs changed since version `since`, by run, oldest run first.
pub(crate) async fn node_changes_in(
    transaction: ControlTransaction,
    run: (Uuid, Option<i64>),
) -> Result<(ControlTransaction, RunNodeChanges), ControlError> {
    let (transaction, (version, full, runs)) =
        dagnet_server::runs::main::lifecycle::node_changes_in::node_changes_in::<SqlRunHost>(
            transaction,
            run,
        )
        .await?;
    Ok((
        transaction,
        RunNodeChanges {
            version,
            full,
            runs,
        },
    ))
}

/// Edges between the nodes of the run and its member runs, from the snapshot each was pinned to. A run holds a managed source and its loader as one node, the source, as `sqb dag` draws them: the source reads what its loader reads, and a node reading a loader reads the run's sources that loader writes.
pub(crate) async fn run_edges_in(
    mut transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<RunEdgeRecord>), ControlError> {
    let by_snapshot: BTreeMap<Uuid, BTreeSet<String>>;
    (transaction, by_snapshot) = pinned_node_keys(transaction, run_id).await?;
    let mut edges: BTreeSet<RunEdgeRecord> = BTreeSet::new();
    for (snapshot_id, keys) in by_snapshot {
        let nodes;
        (transaction, nodes) = read_snapshot_nodes(transaction, snapshot_id, &keys).await?;
        let deps = |node: &SnapshotNode| -> Vec<String> {
            match node.definition.get("deps") {
                Some(Value::Array(deps)) => deps
                    .iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect(),
                _ => Vec::new(),
            }
        };
        let mut writers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (key, node) in nodes
            .iter()
            .filter(|(_, node)| node.kind == SOURCE_NODE_KIND)
        {
            for loader in deps(node)
                .into_iter()
                .filter(|dep| dep.starts_with(LOADER_KEY_PREFIX))
            {
                writers.entry(loader).or_default().insert(key.clone());
            }
        }
        let loaders;
        (transaction, loaders) =
            read_snapshot_nodes(transaction, snapshot_id, &writers.keys().cloned().collect())
                .await?;
        for (to, node) in &nodes {
            let read = deps(node).into_iter().flat_map(|dep| {
                let own = writers
                    .get(&dep)
                    .is_some_and(|sources| sources.contains(to));
                match loaders.get(&dep) {
                    Some(loader) if own => deps(loader),
                    _ => vec![dep],
                }
            });
            for from in read {
                let run_nodes: Vec<String> = if keys.contains(&from) {
                    vec![from]
                } else {
                    writers.get(&from).into_iter().flatten().cloned().collect()
                };
                edges.extend(run_nodes.into_iter().filter(|from| from != to).map(|from| {
                    RunEdgeRecord {
                        from,
                        to: to.clone(),
                    }
                }));
            }
        }
    }
    Ok((transaction, edges.into_iter().collect()))
}

/// The node keys of the run and its member runs, by the snapshot each run was pinned to.
async fn pinned_node_keys(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, BTreeMap<Uuid, BTreeSet<String>>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT DISTINCT r.snapshot_id, n.node_key FROM {prefix}runs r \
         JOIN {prefix}run_nodes n ON n.run_id=r.run_id AND n.kind='node' \
         WHERE r.run_id=$1 OR r.parent_run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let mut by_snapshot: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
    for row in rows {
        let snapshot_id: Uuid = serde_json::from_value(row["snapshot_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let Some(node_key) = row["node_key"].as_str() else {
            return Err(ControlError::Invalid("run node without a key".into()));
        };
        by_snapshot
            .entry(snapshot_id)
            .or_default()
            .insert(node_key.into());
    }
    Ok((transaction, by_snapshot))
}
