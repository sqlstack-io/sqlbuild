//! Bounded metadata projection; it never includes SQL, sampled rows or captured output.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::lifecycle::live_group_counts;
use crate::run_core::runs::_helpers::lifecycle::cancellations::with_cancellations;
use crate::run_core::runs::_helpers::lifecycle::missing_secrets::with_missing_secrets;
use crate::run_core::runs::_helpers::lifecycle::reason_codes::{reason_codes, scheduler_events};
use crate::run_core::runs::_helpers::lifecycle::started_exclusions::started_exclusions;
use crate::run_core::runs::_helpers::lifecycle::worker_stops::worker_stops;
use crate::runs::_helpers::groups::versions::{skipped_versions, version_policies};
use crate::runs::_helpers::lifecycle::failure_causes::failure_causes;
use crate::runs::_helpers::lifecycle::waits::{node_waits, queue_states};

use crate::run_core::runs::models::RunEdgeRecord;
use crate::runs::constants::LOADER_KEY_PREFIX;
use crate::runs::models::{
    RunChange, RunChangeRequest, RunFamily, RunListing, RunNodeChanges, RunNodeRecord,
    RunNodesRecord, RunRecord,
};
use crate::snapshots::constants::SOURCE_NODE_KIND;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::models::SnapshotNode;
use dagnet_server::runs::types::RunsListing;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

const RUN_FIELDS: &str = "s.sqb_version, r.request_json AS rewrite_history, r.ignored_audit_failures, r.request_json AS narrowing, r.request_json AS backfill_window, r.request_json AS member_attempt, r.authored_json AS command, \
         r.request_json AS work, r.request_json AS stale_reads, r.request_json AS settings, r.request_json AS adhoc_jobs";
/// Newest first after an optional cursor, optionally only the runs with a row for one node (queueing writes one per selected node), or the queue in claim order with each run's queue state. A row that can't be read is named by a marker rather than left out or failing the listing.
pub(crate) async fn list_runs_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    listing: RunsListing,
) -> Result<(ControlTransaction, RunListing), ControlError> {
    let (transaction, (runs, unreadable)) =
        dagnet_server::runs::main::history::list_runs::list_runs::<RunRecord>(
            transaction,
            (location_id, target),
            &listing,
            RUN_FIELDS,
        )
        .await?;
    let queue = matches!(listing, RunsListing::Queue(_));
    let (transaction, runs) =
        describe_runs(transaction, (location_id, target), runs, queue).await?;
    Ok((transaction, RunListing { runs, unreadable }))
}

/// A run and the runs its page shows beside it, changed since `since`; `None` when the run is not in this location and target. The family is read whole, a few rows, and only the runs the answer brings are described: each run whose version moved past `since`, and each group run or claimed run not ended. Those change while under way without an event that moves their version (heartbeats, waits another run clears, what members tell their group); a run still waiting in the queue, or ended, changes only by its own events. A `since` newer than the family's version gets every run, marked full.
pub(crate) async fn run_family_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    (run_id, since): (Uuid, Option<i64>),
) -> Result<(ControlTransaction, Option<RunFamily>), ControlError> {
    let (transaction, page) =
        dagnet_server::runs::main::history::run_family::run_family::<RunRecord>(
            transaction,
            (location_id, target),
            (run_id, since),
            RUN_FIELDS,
        )
        .await?;
    let Some(page) = page else {
        return Ok((transaction, None));
    };
    let (transaction, runs) =
        describe_runs(transaction, (location_id, target), page.runs, false).await?;
    Ok((
        transaction,
        Some(RunFamily {
            version: page.version,
            full: page.full,
            run_ids: page.run_ids,
            runs,
        }),
    ))
}

/// What `runs` reads from beyond their own rows: version policies, failure causes, reason codes, cancellations, and the nodes each waits on, or with `queue`, its place in the queue.
async fn describe_runs(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    mut runs: Vec<RunRecord>,
    queue: bool,
) -> Result<(ControlTransaction, Vec<RunRecord>), ControlError> {
    let transaction = version_policies(transaction, &mut runs).await?;
    let transaction = failure_causes(transaction, &mut runs).await?;
    let (transaction, events) = scheduler_events(transaction, &runs).await?;
    skipped_versions(&mut runs, &events)?;
    reason_codes::<RunChangeRequest, _>(&mut runs, &events);
    started_exclusions(&mut runs, &events);
    worker_stops::<RunChange, _>(&mut runs, &events);
    let transaction = with_cancellations::<RunChangeRequest, _>(transaction, &mut runs).await?;
    let transaction =
        live_group_counts::<crate::runs::models::SqlRunHost, _>(transaction, &mut runs).await?;
    let transaction = if queue {
        queue_states(transaction, (location_id, target), &mut runs).await?
    } else {
        node_waits(transaction, (location_id, target), &mut runs).await?
    };
    Ok((transaction, runs))
}

/// The run's nodes, each with the materialization its snapshot gave it when the run was queued and, when a missing secret stopped it, that message.
pub(crate) async fn run_nodes_in(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<RunNodeRecord>), ControlError> {
    let order = transaction.byte_order("node_key");
    let (transaction, nodes) = query_records(transaction,
        &format!("SELECT node_key, status, started_at, ended_at, rows_affected, table_rows, rows_so_far, no_change_reason, \
         materialization, action, error_code, warning_count, skipped_because_of FROM {{prefix}}run_nodes WHERE run_id=$1 AND kind='node' ORDER BY {order}"),
        vec![Parameter::Id(run_id)]).await?;
    let (transaction, mut runs) = with_missing_secrets::<RunChange, _>(
        transaction,
        vec![RunNodesRecord {
            run_id,
            whole: true,
            nodes,
        }],
    )
    .await?;
    Ok((
        transaction,
        runs.pop().map(|run| run.nodes).unwrap_or_default(),
    ))
}

/// The nodes of the run and of each of its member runs changed since version `since`, by run, oldest run first, in at most four statements however many members it has. Every node row records the storage ID of the event that last changed it, and every run the one that last set its node rows; writes take storage IDs in commit order, so a page that applies each answer to the last holds what a full read would. A `since` older than the run's own node set or newer than its version gets every node, marked full, rather than a delta the page can't apply.
pub(crate) async fn node_changes_in(
    transaction: ControlTransaction,
    (run_id, since): (Uuid, Option<i64>),
) -> Result<(ControlTransaction, RunNodeChanges), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT run_id, last_event_storage_id, node_set_storage_id FROM {prefix}runs \
         WHERE run_id=$1 OR parent_run_id=$1 ORDER BY queued_at, run_id",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let mut runs: Vec<(Uuid, Option<i64>)> = Vec::with_capacity(rows.len());
    let mut version = 0;
    for row in rows {
        let member: Uuid = serde_json::from_value(row["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let set = row["node_set_storage_id"].as_i64();
        version = version
            .max(row["last_event_storage_id"].as_i64().unwrap_or(0))
            .max(set.unwrap_or(0));
        runs.push((member, set));
    }
    let own_set = runs
        .iter()
        .find(|(member, _)| *member == run_id)
        .and_then(|(_, set)| *set);
    let since = since.filter(|since| own_set.is_some_and(|set| set <= *since) && *since <= version);
    let (whole, changed): (Vec<Uuid>, Vec<Uuid>) = match since {
        None => (runs.iter().map(|(member, _)| *member).collect(), Vec::new()),
        Some(since) => {
            let (whole, changed): (Vec<&(Uuid, Option<i64>)>, Vec<_>) = runs
                .iter()
                .partition(|(_, set)| set.is_none_or(|set| set > since));
            (
                whole.into_iter().map(|run| run.0).collect(),
                changed.into_iter().map(|run| run.0).collect(),
            )
        }
    };
    let mut by_run: BTreeMap<Uuid, Vec<RunNodeRecord>> = BTreeMap::new();
    let mut transaction = transaction;
    for (members, since) in [(&whole, None), (&changed, since)] {
        if members.is_empty() {
            continue;
        }
        let count = members.len();
        let mut parameters: Vec<Parameter> = members.iter().copied().map(Parameter::Id).collect();
        let changed_since = since.map_or(String::new(), |since| {
            parameters.push(Parameter::Integer(since));
            format!(" AND {{prefix}}run_nodes.changed_storage_id>${}", count + 1)
        });
        let order = transaction.byte_order("node_key");
        let rows;
        (transaction, rows) = query(transaction,
            &format!("SELECT run_id, node_key, status, started_at, ended_at, rows_affected, table_rows, rows_so_far, \
             no_change_reason, materialization, action, error_code, warning_count, skipped_because_of FROM {{prefix}}run_nodes \
             WHERE run_id IN ({}) AND kind='node'{changed_since} ORDER BY run_id, {order}",
             Parameter::placeholders(1..=count)),
            parameters).await?;
        for row in rows {
            let member: Uuid = serde_json::from_value(row["run_id"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            by_run.entry(member).or_default().push(decode_row(row)?);
        }
    }
    let mut records = Vec::with_capacity(runs.len());
    for (member, _) in &runs {
        let is_whole = whole.contains(member);
        let nodes = by_run.remove(member).unwrap_or_default();
        if is_whole || !nodes.is_empty() {
            records.push(RunNodesRecord {
                run_id: *member,
                whole: is_whole,
                nodes,
            });
        }
    }
    let (transaction, runs) = with_missing_secrets::<RunChange, _>(transaction, records).await?;
    Ok((
        transaction,
        RunNodeChanges {
            version,
            full: since.is_none(),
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
