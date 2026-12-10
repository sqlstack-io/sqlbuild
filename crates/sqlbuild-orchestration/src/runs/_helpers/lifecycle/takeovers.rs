//! Which ended runs may still be writing the nodes a run now holds, read from their recorded facts.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::runs::_helpers::lifecycle::claims::claim_id;
use crate::runs::constants::{
    NODE_WAITS_EVENT, NODES_PER_STATEMENT, UNREPORTED_END_KEYS, UNTAGGED_STATEMENTS_EVENT,
    WAREHOUSE_USER_KEY, WORKER_LOST_ERROR_CODE,
};
use crate::runs::models::{NodeWait, RunChange, RunRequest, Takeover};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// The takeovers of the nodes `request`'s run holds when its claim is read: those it writes and isn't waiting for.
pub(crate) async fn held_takeovers(
    transaction: ControlTransaction,
    request: &RunRequest,
    waiting: &BTreeSet<String>,
) -> Result<(ControlTransaction, Vec<Takeover>), ControlError> {
    let held: BTreeSet<String> = request.write_set.difference(waiting).cloned().collect();
    takeovers(transaction, (request.run_id, &request.target), &held).await
}

/// The takeovers of the nodes the run waited for when claimed and other runs have since handed it, which it is no longer `waiting` for.
pub(crate) async fn granted_takeovers(
    transaction: ControlTransaction,
    (run_id, claim_id): (Uuid, Uuid),
    waiting: &BTreeSet<String>,
) -> Result<(ControlTransaction, Vec<Takeover>), ControlError> {
    let waits_event = Uuid::new_v5(&claim_id, NODE_WAITS_EVENT.as_bytes());
    let (transaction, rows) = query(
        transaction,
        "SELECT e.payload, r.target FROM recall_events e JOIN sqb_runs r ON r.run_id=$2 WHERE e.event_id=$1",
        vec![Parameter::Text(waits_event.to_string()), Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.first() else {
        return Ok((transaction, Vec::new()));
    };
    let waits: Vec<NodeWait> = serde_json::from_value(row["payload"]["waits"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let granted: BTreeSet<String> = waits
        .into_iter()
        .map(|wait| wait.node_key)
        .filter(|node| !waiting.contains(node))
        .collect();
    let target: String = row["target"].as_str().unwrap_or_default().to_owned();
    takeovers(transaction, (run_id, &target), &granted).await
}

/// The ended runs whose statements may still write those of `nodes` the run holds but hasn't started: for each node, the latest other run on `target` to start it, when the scheduler ended that run rather than its worker and the worker never finished the node, or only reported it cancelled, as it does for a node it gave up waiting on.
async fn takeovers(
    transaction: ControlTransaction,
    (run_id, target): (Uuid, &str),
    nodes: &BTreeSet<String>,
) -> Result<(ControlTransaction, Vec<Takeover>), ControlError> {
    let (transaction, unstarted) = unstarted(transaction, run_id, nodes).await?;
    let (transaction, mut left) = left_running(transaction, (run_id, target), &unstarted).await?;
    let (mut transaction, ended) = unreported_ends(transaction, left.keys().copied()).await?;
    left.retain(|previous, _| ended.contains(previous));
    let mut found: Vec<Takeover> = Vec::with_capacity(left.len());
    for (previous, node_keys) in left {
        let (warehouse_user, untagged_statements);
        (transaction, (warehouse_user, untagged_statements)) =
            statement_owner(transaction, previous).await?;
        found.push(Takeover {
            run_id: previous,
            node_keys,
            warehouse_user,
            untagged_statements,
        });
    }
    Ok((transaction, found))
}

/// Those of `nodes` the run has not started, including any it has yet to plan.
async fn unstarted(
    mut transaction: ControlTransaction,
    run_id: Uuid,
    nodes: &BTreeSet<String>,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let mut unstarted: BTreeSet<String> = nodes.clone();
    let nodes: Vec<&String> = nodes.iter().collect();
    for chunk in nodes.chunks(NODES_PER_STATEMENT) {
        let mut parameters = vec![Parameter::Id(run_id)];
        parameters.extend(chunk.iter().map(|node| Parameter::Text((*node).clone())));
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT node_key FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' \
                 AND started_at IS NOT NULL AND node_key IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            parameters,
        )
        .await?;
        for row in &rows {
            if let Some(node) = row.get("node_key").and_then(serde_json::Value::as_str) {
                unstarted.remove(node);
            }
        }
    }
    Ok((transaction, unstarted))
}

/// Each other run on `target` that was the latest to start one of `nodes` and never finished it itself, with those nodes.
async fn left_running(
    mut transaction: ControlTransaction,
    (run_id, target): (Uuid, &str),
    nodes: &BTreeSet<String>,
) -> Result<(ControlTransaction, BTreeMap<Uuid, BTreeSet<String>>), ControlError> {
    let mut left: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
    let nodes: Vec<&String> = nodes.iter().collect();
    for chunk in nodes.chunks(NODES_PER_STATEMENT) {
        let mut parameters = vec![
            Parameter::Text(target.to_owned()),
            Parameter::Id(run_id),
            Parameter::Text(WORKER_LOST_ERROR_CODE.into()),
        ];
        parameters.extend(chunk.iter().map(|node| Parameter::Text((*node).clone())));
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT n.run_id, n.node_key FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
                 WHERE r.target=$1 AND n.run_id<>$2 AND n.kind='node' AND n.writes \
                 AND n.started_at IS NOT NULL \
                 AND (n.finished_storage_id IS NULL OR n.error_code=$3 OR n.status='cancelled') \
                 AND n.node_key IN ({}) AND NOT EXISTS (\
                 SELECT 1 FROM sqb_run_nodes m JOIN sqb_runs q ON q.run_id=m.run_id \
                 WHERE m.node_key=n.node_key AND m.kind='node' AND m.run_id<>$2 \
                 AND q.target=r.target AND m.started_at>n.started_at)",
                Parameter::placeholders(4..=chunk.len() + 3)
            ),
            parameters,
        )
        .await?;
        for row in rows {
            let (Some(previous), Some(node)) = (
                row.get("run_id").and_then(serde_json::Value::as_str),
                row.get("node_key").and_then(serde_json::Value::as_str),
            ) else {
                continue;
            };
            let previous = Uuid::parse_str(previous)
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            left.entry(previous).or_default().insert(node.to_owned());
        }
    }
    Ok((transaction, left))
}

/// Those of `runs` the scheduler ended because their worker stopped or was stopped without ending them.
async fn unreported_ends(
    mut transaction: ControlTransaction,
    runs: impl Iterator<Item = Uuid>,
) -> Result<(ControlTransaction, BTreeSet<Uuid>), ControlError> {
    let mut ends: BTreeMap<String, Uuid> = BTreeMap::new();
    for run in runs {
        for key in UNREPORTED_END_KEYS {
            ends.insert(
                Uuid::new_v5(&claim_id(run), key.as_bytes()).to_string(),
                run,
            );
        }
    }
    let mut ended: BTreeSet<Uuid> = BTreeSet::new();
    let ids: Vec<&String> = ends.keys().collect();
    for chunk in ids.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT event_id FROM recall_events WHERE event_id IN ({})",
                Parameter::placeholders(1..=chunk.len())
            ),
            chunk
                .iter()
                .map(|id| Parameter::Text((*id).clone()))
                .collect(),
        )
        .await?;
        ended.extend(
            rows.iter()
                .filter_map(|row| ends.get(row.get("event_id")?.as_str()?).copied()),
        );
    }
    Ok((transaction, ended))
}

/// The warehouse user `run`'s worker reported, and the most statements it reported sending without its tag.
async fn statement_owner(
    transaction: ControlTransaction,
    run: Uuid,
) -> Result<(ControlTransaction, (Option<String>, u32)), ControlError> {
    let user_event = Uuid::new_v5(&claim_id(run), WAREHOUSE_USER_KEY.as_bytes());
    let (transaction, rows) = query(
        transaction,
        "SELECT payload FROM recall_events WHERE event_id=$1 OR (invocation_id=$2 AND event_type=$3)",
        vec![
            Parameter::Text(user_event.to_string()),
            Parameter::Text(format!("scheduler/{run}")),
            Parameter::Text(UNTAGGED_STATEMENTS_EVENT.into()),
        ],
    )
    .await?;
    let mut owner: (Option<String>, u32) = (None, 0);
    for row in &rows {
        match RunChange::stored(row.get("payload").unwrap_or(&serde_json::Value::Null))? {
            Some(RunChange::WarehouseUser { user }) => owner.0 = Some(user),
            Some(RunChange::UntaggedStatements { count }) => owner.1 = owner.1.max(count),
            _ => {}
        }
    }
    Ok((transaction, owner))
}
