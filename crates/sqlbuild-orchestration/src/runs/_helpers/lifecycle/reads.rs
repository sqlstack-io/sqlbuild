//! Bounded metadata projection; it never includes SQL, sampled rows or captured output.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::runs::_helpers::groups::versions::{skipped_versions, version_policies};
use crate::runs::_helpers::lifecycle::cancellations::with_cancellations;
use crate::runs::_helpers::lifecycle::failure_causes::failure_causes;
use crate::runs::_helpers::lifecycle::missing_secrets::with_missing_secrets;
use crate::runs::_helpers::lifecycle::waits::{node_waits, queue_states};

use crate::runs::models::{RunEdgeRecord, RunNodeRecord, RunNodesRecord, RunRecord};
use crate::runs::types::RunsListing;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::store::errors::ControlError;
use crate::store::main::decode_row::decode_row;
use crate::store::main::query::query;
use crate::store::main::query_records::query_records;
use crate::store::models::{ControlTransaction, Parameter};

/// Newest first after an optional cursor, optionally only the runs with a row for one node (queueing writes one per selected node), or the queue in claim order with each run's queue state.
pub(crate) async fn list_runs_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    listing: RunsListing,
) -> Result<(ControlTransaction, Vec<RunRecord>), ControlError> {
    let (limit, before, node) = match &listing {
        RunsListing::Newest(limit, before) => (*limit, *before, None),
        RunsListing::Selecting(node, limit, before) => (*limit, *before, Some(node.clone())),
        RunsListing::Queue(limit) => (*limit, None, None),
        RunsListing::Around(_) => (1000, None, None),
    };
    let mut parameters = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Integer(i64::from(limit.min(1000))),
    ];
    let filter = match (&listing, before) {
        (RunsListing::Around(run_id), _) => {
            parameters.push(Parameter::Id(*run_id));
            "AND r.run_id IN (SELECT run_id FROM sqb_runs WHERE run_id=$4 \
             UNION SELECT run_id FROM sqb_runs WHERE parent_run_id=$4 \
             UNION SELECT run_id FROM sqb_runs WHERE rerun_of_run_id=$4 \
             UNION SELECT parent_run_id FROM sqb_runs WHERE run_id=$4 \
             UNION SELECT rerun_of_run_id FROM sqb_runs WHERE run_id=$4) \
             ORDER BY r.queued_at DESC, r.run_id DESC".to_owned()
        }
        (RunsListing::Queue(_), _) => {
            "AND r.status='queued' AND r.worker_instance IS NULL ORDER BY r.priority DESC, r.queued_at, r.run_id".to_owned()
        }
        (_, before) => {
            let selecting = node.map_or(String::new(), |node| {
                parameters.push(Parameter::Text(node));
                format!("AND EXISTS (SELECT 1 FROM sqb_run_nodes n WHERE n.run_id=r.run_id AND n.node_key=${} AND n.kind='node') ", parameters.len())
            });
            let after = before.map_or(String::new(), |(queued_at, run_id)| {
                parameters.extend([Parameter::Time(queued_at), Parameter::Id(run_id)]);
                let (time, id) = (parameters.len() - 1, parameters.len());
                format!("AND (r.queued_at<${time} OR (r.queued_at=${time} AND r.run_id<${id})) ")
            });
            format!("{selecting}{after}ORDER BY r.queued_at DESC, r.run_id DESC")
        }
    };
    let (transaction, mut runs) = query_records(transaction, &format!(
        "SELECT r.run_id, r.location_id, r.target, r.snapshot_id, s.generation AS snapshot_generation, s.git_revision, \
         s.git_dirty, s.sqb_version, r.image_id, r.job_key, r.kind, r.origin, r.parent_run_id, r.root_run_id, \
         r.trigger_id, t.name AS trigger_name, r.tick_id, r.rerun_of_run_id, r.requested_by, p.name AS requester_name, r.priority, \
         r.rewrite_history, r.status, r.status_reason, r.queued_at, r.launched_at, r.started_at, r.ended_at, r.cancel_requested_at, \
         r.last_heartbeat_at, r.node_counts_json, r.ignored_audit_failures, r.last_event_storage_id, r.request_json AS narrowing, r.request_json AS backfill_window, r.request_json AS member_attempt, r.authored_json AS command, \
         r.request_json AS work, r.request_json AS stale_reads \
         FROM sqb_runs r LEFT JOIN sqb_triggers t ON t.trigger_id=r.trigger_id \
         LEFT JOIN sqb_snapshots s ON s.snapshot_id=r.snapshot_id \
         LEFT JOIN sqb_principals p ON 'principal:' || CAST(p.principal_id AS TEXT)=r.requested_by \
         WHERE r.location_id=$1 AND r.target=$2 {filter} LIMIT $3"),
        parameters).await?;
    let transaction = version_policies(transaction, &mut runs).await?;
    let transaction = skipped_versions(transaction, &mut runs).await?;
    let transaction = failure_causes(transaction, &mut runs).await?;
    let transaction = with_cancellations(transaction, &mut runs).await?;
    if !matches!(listing, RunsListing::Queue(_)) {
        let transaction = node_waits(transaction, (location_id, target), &mut runs).await?;
        return Ok((transaction, runs));
    }
    let transaction = queue_states(transaction, (location_id, target), &mut runs).await?;
    Ok((transaction, runs))
}

/// The run's nodes, each with the materialization its snapshot gave it when the run was queued and, when a missing secret stopped it, that message.
pub(crate) async fn run_nodes_in(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<RunNodeRecord>), ControlError> {
    let (transaction, nodes) = query_records(transaction,
        "SELECT node_key, status, started_at, ended_at, rows_affected, table_rows, rows_so_far, no_change_reason, \
         materialization, action, error_code, skipped_because_of FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' ORDER BY node_key",
        vec![Parameter::Id(run_id)]).await?;
    let (transaction, mut runs) =
        with_missing_secrets(transaction, vec![RunNodesRecord { run_id, nodes }]).await?;
    Ok((
        transaction,
        runs.pop().map(|run| run.nodes).unwrap_or_default(),
    ))
}

/// The nodes of the run and of each of its member runs, by run, oldest run first, in at most three statements however many members it has.
pub(crate) async fn member_nodes_in(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<RunNodesRecord>), ControlError> {
    let (transaction, runs) = query(
        transaction,
        "SELECT run_id FROM sqb_runs WHERE run_id=$1 OR parent_run_id=$1 ORDER BY queued_at, run_id",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let (transaction, rows) = query(transaction,
        "SELECT n.run_id, n.node_key, n.status, n.started_at, n.ended_at, n.rows_affected, n.table_rows, n.rows_so_far, \
         n.no_change_reason, n.materialization, n.action, n.error_code, n.skipped_because_of FROM sqb_runs r \
         JOIN sqb_run_nodes n ON n.run_id=r.run_id AND n.kind='node' WHERE r.run_id=$1 OR r.parent_run_id=$1 \
         ORDER BY n.run_id, n.node_key",
        vec![Parameter::Id(run_id)]).await?;
    let mut by_run: BTreeMap<Uuid, Vec<RunNodeRecord>> = BTreeMap::new();
    for row in rows {
        let member: Uuid = serde_json::from_value(row["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        by_run.entry(member).or_default().push(decode_row(row)?);
    }
    let mut records = Vec::with_capacity(runs.len());
    for row in runs {
        let member: Uuid = serde_json::from_value(row["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let nodes = by_run.remove(&member).unwrap_or_default();
        records.push(RunNodesRecord {
            run_id: member,
            nodes,
        });
    }
    with_missing_secrets(transaction, records).await
}

/// Edges between the nodes of the run and its member runs, from the snapshot each was pinned to.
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
        for (to, node) in &nodes {
            let Some(Value::Array(deps)) = node.definition.get("deps") else {
                continue;
            };
            let from = deps.iter().filter_map(Value::as_str);
            edges.extend(
                from.filter(|from| keys.contains(*from))
                    .map(|from| RunEdgeRecord {
                        from: from.into(),
                        to: to.clone(),
                    }),
            );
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
        "SELECT DISTINCT r.snapshot_id, n.node_key FROM sqb_runs r \
         JOIN sqb_run_nodes n ON n.run_id=r.run_id AND n.kind='node' \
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
