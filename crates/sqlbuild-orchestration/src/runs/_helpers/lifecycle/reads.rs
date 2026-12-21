//! Bounded metadata projection; it never includes SQL, sampled rows or captured output.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::runs::_helpers::groups::lifecycle::live_group_counts;
use crate::runs::_helpers::groups::versions::{skipped_versions, version_policies};
use crate::runs::_helpers::lifecycle::cancellations::with_cancellations;
use crate::runs::_helpers::lifecycle::failure_causes::failure_causes;
use crate::runs::_helpers::lifecycle::missing_secrets::with_missing_secrets;
use crate::runs::_helpers::lifecycle::reason_codes::{reason_codes, scheduler_events};
use crate::runs::_helpers::lifecycle::started_exclusions::started_exclusions;
use crate::runs::_helpers::lifecycle::waits::{node_waits, queue_states};
use crate::runs::_helpers::lifecycle::worker_stops::worker_stops;
use dagnet_server::runs::main::queue::decode_failure::decode_failure;

use crate::runs::constants::LOADER_KEY_PREFIX;
use crate::runs::models::{
    RunEdgeRecord, RunFamily, RunKind, RunListing, RunNodeChanges, RunNodeRecord, RunNodesRecord,
    RunRecord, UnreadableRun,
};
use crate::runs::types::RunsListing;
use crate::snapshots::constants::SOURCE_NODE_KIND;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::models::SnapshotNode;
use dagnet_server::groups::models::RunStatus;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// Newest first after an optional cursor, optionally only the runs with a row for one node (queueing writes one per selected node), or the queue in claim order with each run's queue state. A row that can't be read is named by a marker rather than left out or failing the listing.
pub(crate) async fn list_runs_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    listing: RunsListing,
) -> Result<(ControlTransaction, RunListing), ControlError> {
    let (limit, before, node) = match &listing {
        RunsListing::Newest(limit, before) => (*limit, *before, None),
        RunsListing::Selecting(node, limit, before) => (*limit, *before, Some(node.clone())),
        RunsListing::Queue(limit) => (*limit, None, None),
    };
    let mut parameters = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Integer(i64::from(limit.min(1000))),
    ];
    let filter = match (&listing, before) {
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
    let (transaction, (runs, unreadable)) = runs_where(transaction, &filter, parameters).await?;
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
    let parameters = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Integer(1000),
        Parameter::Id(run_id),
    ];
    let filter = "AND r.run_id IN (SELECT run_id FROM sqb_runs WHERE run_id=$4 \
         UNION SELECT run_id FROM sqb_runs WHERE parent_run_id=$4 \
         UNION SELECT run_id FROM sqb_runs WHERE rerun_of_run_id=$4 \
         UNION SELECT parent_run_id FROM sqb_runs WHERE run_id=$4 \
         UNION SELECT rerun_of_run_id FROM sqb_runs WHERE run_id=$4) \
         ORDER BY r.queued_at DESC, r.run_id DESC";
    let (mut transaction, (mut runs, unreadable)) =
        runs_where(transaction, filter, parameters).await?;
    if let Some(run) = unreadable.into_iter().next() {
        return Err(ControlError::Invalid(run.error));
    }
    if !runs.iter().any(|run| run.run_id == run_id) {
        return Ok((transaction, None));
    }
    let version = runs
        .iter()
        .map(|run| run.last_event_storage_id)
        .max()
        .unwrap_or(0);
    let since = since.filter(|since| *since <= version);
    let run_ids: Vec<Uuid> = runs.iter().map(|run| run.run_id).collect();
    if let Some(since) = since {
        let unmoved: Vec<Uuid> = runs
            .iter()
            .filter(|run| run.last_event_storage_id <= since && !run.status.is_terminal())
            .map(|run| run.run_id)
            .collect();
        let claimed: BTreeSet<Uuid>;
        (transaction, claimed) = claimed_runs(transaction, &unmoved).await?;
        runs.retain(|run| {
            run.last_event_storage_id > since
                || (!run.status.is_terminal()
                    && (run.kind == RunKind::JobGroup
                        || run.status != RunStatus::Queued
                        || claimed.contains(&run.run_id)))
        });
    }
    let (transaction, runs) =
        describe_runs(transaction, (location_id, target), runs, false).await?;
    Ok((
        transaction,
        Some(RunFamily {
            version,
            full: since.is_none(),
            run_ids,
            runs,
        }),
    ))
}

/// Which of `run_ids` a worker has claimed.
async fn claimed_runs(
    transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeSet<Uuid>), ControlError> {
    if run_ids.is_empty() {
        return Ok((transaction, BTreeSet::new()));
    }
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT run_id FROM sqb_runs WHERE worker_instance IS NOT NULL AND run_id IN ({})",
            Parameter::placeholders(1..=run_ids.len())
        ),
        run_ids.iter().copied().map(Parameter::Id).collect(),
    )
    .await?;
    let claimed: Result<BTreeSet<Uuid>, ControlError> = rows
        .iter()
        .filter_map(|row| row.get("run_id").and_then(Value::as_str))
        .map(|id| Uuid::parse_str(id).map_err(|error| ControlError::Invalid(error.to_string())))
        .collect();
    Ok((transaction, claimed?))
}

/// The runs `filter` keeps, after the location and target in `$1` and `$2` and at most `$3` of them, each decoded on its own: the rows that decode, and a marker for each that doesn't, in the order the filter sets.
async fn runs_where(
    transaction: ControlTransaction,
    filter: &str,
    parameters: Vec<Parameter>,
) -> Result<(ControlTransaction, (Vec<RunRecord>, Vec<UnreadableRun>)), ControlError> {
    let (transaction, rows) = query(transaction, &format!(
        "SELECT r.run_id, r.location_id, r.target, r.snapshot_id, s.generation AS snapshot_generation, s.git_revision, \
         s.git_dirty, s.sqb_version, r.image_id, r.job_key, r.kind, r.origin, r.parent_run_id, r.root_run_id, \
         r.trigger_id, t.name AS trigger_name, r.tick_id, r.rerun_of_run_id, r.requested_by, p.name AS requester_name, r.priority, \
         r.request_json AS rewrite_history, r.status, r.status_reason, r.queued_at, r.launched_at, r.started_at, r.ended_at, r.cancel_requested_at, \
         r.last_heartbeat_at, r.node_counts_json, r.ignored_audit_failures, r.last_event_storage_id, r.request_json AS narrowing, r.request_json AS backfill_window, r.request_json AS member_attempt, r.authored_json AS command, \
         r.request_json AS work, r.request_json AS stale_reads, r.request_json AS settings, r.request_json AS adhoc_jobs \
         FROM sqb_runs r LEFT JOIN sqb_triggers t ON t.trigger_id=r.trigger_id \
         LEFT JOIN sqb_snapshots s ON s.snapshot_id=r.snapshot_id \
         LEFT JOIN sqb_principals p ON 'principal:' || CAST(p.principal_id AS TEXT)=r.requested_by \
         WHERE r.location_id=$1 AND r.target=$2 {filter} LIMIT $3"),
        parameters).await?;
    let mut runs: Vec<RunRecord> = Vec::with_capacity(rows.len());
    let mut unreadable: Vec<UnreadableRun> = Vec::new();
    for row in rows {
        let key: Row = [("run_id", &row), ("queued_at", &row)]
            .into_iter()
            .map(|(column, row)| {
                (
                    column.to_owned(),
                    row.get(column).cloned().unwrap_or(Value::Null),
                )
            })
            .collect();
        match decode_row::<RunRecord>(row) {
            Ok(run) => runs.push(run),
            Err(error) => {
                let why = decode_failure(error);
                let marker: UnreadableRun = decode_row(
                    key.into_iter()
                        .chain([("error".to_owned(), Value::String(why.clone()))])
                        .collect(),
                )
                .map_err(|_| ControlError::Invalid(why))?;
                unreadable.push(marker);
            }
        }
    }
    Ok((transaction, (runs, unreadable)))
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
    reason_codes(&mut runs, &events);
    started_exclusions(&mut runs, &events);
    worker_stops(&mut runs, &events);
    let transaction = with_cancellations(transaction, &mut runs).await?;
    let transaction = live_group_counts(transaction, &mut runs).await?;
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
         materialization, action, error_code, warning_count, skipped_because_of FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' ORDER BY {order}"),
        vec![Parameter::Id(run_id)]).await?;
    let (transaction, mut runs) = with_missing_secrets(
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
        "SELECT run_id, last_event_storage_id, node_set_storage_id FROM sqb_runs \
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
            format!(" AND sqb_run_nodes.changed_storage_id>${}", count + 1)
        });
        let order = transaction.byte_order("node_key");
        let rows;
        (transaction, rows) = query(transaction,
            &format!("SELECT run_id, node_key, status, started_at, ended_at, rows_affected, table_rows, rows_so_far, \
             no_change_reason, materialization, action, error_code, warning_count, skipped_because_of FROM sqb_run_nodes \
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
    let (transaction, runs) = with_missing_secrets(transaction, records).await?;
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
