//! Bounded metadata projection; it never includes SQL, sampled rows or captured output.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::lifecycle::live_group_counts;
use crate::run_core::runs::_helpers::lifecycle::cancellations::with_cancellations;
use crate::run_core::runs::_helpers::lifecycle::missing_secrets::with_missing_secrets;
use crate::run_core::runs::_helpers::lifecycle::reason_codes::{reason_codes, scheduler_events};
use crate::run_core::runs::_helpers::lifecycle::started_exclusions::started_exclusions;
use crate::run_core::runs::_helpers::lifecycle::waits::{node_waits, queue_states};
use crate::run_core::runs::_helpers::lifecycle::worker_stops::worker_stops;
use crate::run_core::runs::constants::LISTED_NODE_KINDS;
use crate::run_core::runs::types::{ListedRunNodesFields, NodeChanges, RunHost};
use dagnet_server::runs::models::{FamilyPage, UnreadableRun};
use dagnet_server::runs::types::RunsListing;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Newest first after an optional cursor, optionally only the runs with a row for one node (queueing writes one per selected node), or the queue in claim order with each run's queue state. A row that can't be read is named by a marker rather than left out or failing the listing.
pub(crate) async fn list_runs_in<H: RunHost>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    listing: RunsListing,
) -> Result<(ControlTransaction, (Vec<H::Record>, Vec<UnreadableRun>)), ControlError> {
    let (transaction, (runs, unreadable)) =
        dagnet_server::runs::main::history::list_runs::list_runs::<H::Record>(
            transaction,
            (location_id, target),
            &listing,
            (H::RUN_FIELDS, LISTED_NODE_KINDS),
        )
        .await?;
    let queue = matches!(listing, RunsListing::Queue(_));
    let (transaction, runs) =
        describe_runs::<H>(transaction, (location_id, target), runs, queue).await?;
    Ok((transaction, (runs, unreadable)))
}

/// A run and the runs its page shows beside it, changed since `since`; `None` when the run is not in this location and target. The family is read whole, a few rows, and only the runs the answer brings are described: each run whose version moved past `since`, and each group run or claimed run not ended. Those change while under way without an event that moves their version (heartbeats, waits another run clears, what members tell their group); a run still waiting in the queue, or ended, changes only by its own events. A `since` newer than the family's version gets every run, marked full.
pub(crate) async fn run_family_in<H: RunHost>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    (run_id, since): (Uuid, Option<i64>),
) -> Result<(ControlTransaction, Option<FamilyPage<H::Record>>), ControlError> {
    let (transaction, page) =
        dagnet_server::runs::main::history::run_family::run_family::<H::Record>(
            transaction,
            (location_id, target),
            (run_id, since),
            H::RUN_FIELDS,
        )
        .await?;
    let Some(mut page) = page else {
        return Ok((transaction, None));
    };
    let runs = std::mem::take(&mut page.runs);
    let (transaction, runs) =
        describe_runs::<H>(transaction, (location_id, target), runs, false).await?;
    page.runs = runs;
    Ok((transaction, Some(page)))
}

/// What `runs` reads from beyond their own rows: version policies, failure causes, reason codes, cancellations, and the nodes each waits on, or with `queue`, its place in the queue.
async fn describe_runs<H: RunHost>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    runs: Vec<H::Record>,
    queue: bool,
) -> Result<(ControlTransaction, Vec<H::Record>), ControlError> {
    let (transaction, runs) = H::describe_records(transaction, runs).await?;
    let (transaction, events) = scheduler_events::<H, _>(transaction, &runs).await?;
    let mut runs = H::describe_events(runs, &events)?;
    reason_codes::<H::ChangeRequest, _>(&mut runs, &events);
    started_exclusions(&mut runs, &events);
    worker_stops::<H::Change, _>(&mut runs, &events);
    let transaction = with_cancellations::<H::ChangeRequest, _>(transaction, &mut runs).await?;
    let transaction = live_group_counts::<H, _>(transaction, &mut runs).await?;
    let transaction = if queue {
        queue_states::<H, _>(transaction, (location_id, target), &mut runs).await?
    } else {
        node_waits(transaction, (location_id, target), &mut runs).await?
    };
    Ok((transaction, runs))
}

/// The run's nodes, each with the materialization its snapshot gave it when the run was queued and, when a missing secret stopped it, that message.
pub(crate) async fn run_nodes_in<H: RunHost>(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<H::NodeRecord>), ControlError> {
    let order = transaction.byte_order("node_key");
    let (transaction, nodes) = query_records(transaction,
        &format!("SELECT node_key, status, started_at, ended_at, rows_affected, table_rows, rows_so_far, no_change_reason, \
         materialization, action, error_code, warning_count, skipped_because_of FROM {{prefix}}run_nodes WHERE run_id=$1 AND kind='node' ORDER BY {order}"),
        vec![Parameter::Id(run_id)]).await?;
    let (transaction, mut runs) = with_missing_secrets::<H::Change, _>(
        transaction,
        vec![H::RunNodes::listed(run_id, true, nodes)],
    )
    .await?;
    Ok((
        transaction,
        runs.pop().map(H::RunNodes::into_nodes).unwrap_or_default(),
    ))
}

/// The nodes of the run and of each of its member runs changed since version `since`, by run, oldest run first, in at most four statements however many members it has. Every node row records the storage ID of the event that last changed it, and every run the one that last set its node rows; writes take storage IDs in commit order, so a page that applies each answer to the last holds what a full read would. A `since` older than the run's own node set or newer than its version gets every node, marked full, rather than a delta the page can't apply.
pub(crate) async fn node_changes_in<H: RunHost>(
    transaction: ControlTransaction,
    (run_id, since): (Uuid, Option<i64>),
) -> Result<(ControlTransaction, NodeChanges<H::RunNodes>), ControlError> {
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
    let mut by_run: BTreeMap<Uuid, Vec<H::NodeRecord>> = BTreeMap::new();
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
            records.push(H::RunNodes::listed(*member, is_whole, nodes));
        }
    }
    let (transaction, runs) = with_missing_secrets::<H::Change, _>(transaction, records).await?;
    Ok((transaction, (version, since.is_none(), runs)))
}
