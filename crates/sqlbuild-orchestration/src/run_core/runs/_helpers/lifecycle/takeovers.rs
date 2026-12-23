//! Which ended runs may still be writing the nodes a run now holds, read from their recorded facts.

use crate::run_core::runs::types::RunChangeKind;
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::run_core::lost_runs::main::block_clears_at::block_clears_at;
use crate::run_core::lost_runs::models::{LostRunBlock, LostRunBlocks, StaleClaimTimeout};
use crate::run_core::runs::constants::{EXTERNAL_WORK_ERROR_CODE, WORKER_LOST_ERROR_CODE};
use crate::run_core::runs::constants::{
    LOST_RUN_STATEMENTS_ERROR_CODE, STATEMENTS_CONFIRMED_STOPPED_KEY, UNTAGGED_STATEMENTS_EVENT,
    WAREHOUSE_DEADLINE_KEY, WAREHOUSE_USER_KEY,
};
use crate::run_core::runs::models::ChangeView;
use crate::run_core::runs::models::Takeover;
use crate::run_core::runs::types::RunRequestFields;
use dagnet_server::runs::constants::NODE_WAITS_EVENT;
use dagnet_server::runs::constants::NODES_PER_STATEMENT;
use dagnet_server::runs::main::claims::claim_id::claim_id;
use dagnet_server::runs::models::NodeWait;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// A node row `n` its run started and wrote, and never finished itself: unfinished, failed as lost (`$3`) or lost while stopping (`$4`), or only reported cancelled.
const UNFINISHED_WRITE: &str = "n.kind='node' AND n.writes AND n.started_at IS NOT NULL \
     AND (n.finished_storage_id IS NULL OR n.error_code IN ($3,$4) OR n.status='cancelled')";

/// The takeovers of the nodes `request`'s run holds when its claim is read: those it writes and isn't waiting for.
pub(crate) async fn held_takeovers<C: RunChangeKind>(
    transaction: ControlTransaction,
    (request, limit): (&impl RunRequestFields, StaleClaimTimeout),
    waiting: &BTreeSet<String>,
) -> Result<(ControlTransaction, Vec<Takeover>), ControlError> {
    let held: BTreeSet<String> = request.write_set().difference(waiting).cloned().collect();
    takeovers::<C>(
        transaction,
        (request.run_id(), request.target(), limit),
        &held,
    )
    .await
}

/// The takeovers of the nodes the run waited for when claimed and other runs have since handed it, which it is no longer `waiting` for.
pub(crate) async fn granted_takeovers<C: RunChangeKind>(
    transaction: ControlTransaction,
    (run_id, claim_id, limit): (Uuid, Uuid, StaleClaimTimeout),
    waiting: &BTreeSet<String>,
) -> Result<(ControlTransaction, Vec<Takeover>), ControlError> {
    let waits_event = Uuid::new_v5(&claim_id, NODE_WAITS_EVENT.as_bytes());
    let (transaction, rows) = query(
        transaction,
        "SELECT e.payload, r.target FROM recall_events e JOIN {prefix}runs r ON r.run_id=$2 WHERE e.event_id=$1",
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
    takeovers::<C>(transaction, (run_id, &target, limit), &granted).await
}

/// The ended runs whose statements may still write those of `nodes` the run holds but hasn't started: for each node, the latest other run on `target` to start it, when the scheduler ended that run rather than its worker and the worker never finished the node, or only reported it cancelled, as it does for a node it gave up waiting on; never one a person confirmed stopped.
async fn takeovers<C: RunChangeKind>(
    transaction: ControlTransaction,
    (run_id, target, limit): (Uuid, &str, StaleClaimTimeout),
    nodes: &BTreeSet<String>,
) -> Result<(ControlTransaction, Vec<Takeover>), ControlError> {
    let (transaction, unstarted) = unstarted(transaction, run_id, nodes).await?;
    let (transaction, writers) =
        lost_writers::<C>(transaction, (run_id, target, limit), &unstarted).await?;
    Ok((
        transaction,
        writers.into_iter().map(|(writer, _)| writer).collect(),
    ))
}

/// The ended runs whose statements may still write `nodes`: for each node, the latest run on `target` other than `run_id` to start it, when the scheduler ended that run rather than its worker and the worker never finished the node; never one a person confirmed stopped.
async fn lost_writers<C: RunChangeKind>(
    transaction: ControlTransaction,
    (run_id, target, limit): (Uuid, &str, StaleClaimTimeout),
    nodes: &BTreeSet<String>,
) -> Result<(ControlTransaction, Vec<(Takeover, DateTime<Utc>)>), ControlError> {
    let (transaction, mut left) = left_running(transaction, (run_id, target), nodes).await?;
    let (transaction, ended) =
        recorded(transaction, left.keys().copied(), &UNREPORTED_END_KEYS).await?;
    let (mut transaction, confirmed) = recorded(
        transaction,
        left.keys().copied(),
        &[STATEMENTS_CONFIRMED_STOPPED_KEY],
    )
    .await?;
    left.retain(|previous, _| ended.contains(previous) && !confirmed.contains(previous));
    let mut found: Vec<(Takeover, DateTime<Utc>)> = Vec::with_capacity(left.len());
    for (previous, node_keys) in left {
        let owner: StatementOwner;
        (transaction, owner) = statement_owner::<C>(transaction, previous).await?;
        let (lost_at, clears_at) = owner.lost_and_clears_at(limit)?;
        found.push((
            Takeover {
                run_id: previous,
                node_keys,
                clears_at,
                warehouse_user: owner.user,
                untagged_statements: owner.untagged,
            },
            lost_at,
        ));
    }
    Ok((transaction, found))
}

/// The lost runs still blocking the nodes run `run_id` on `target`, or one of its members, failed with `R015`, and, when it is a lost run itself, the nodes it still blocks; a block whose age limit has passed is left out.
pub(crate) async fn lost_run_blocks<C: RunChangeKind>(
    transaction: ControlTransaction,
    (run_id, target, limit): (Uuid, &str, StaleClaimTimeout),
) -> Result<(ControlTransaction, LostRunBlocks), ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key FROM {prefix}run_nodes WHERE kind='node' AND error_code=$2 \
         AND (run_id=$1 OR run_id IN (SELECT run_id FROM {prefix}runs WHERE parent_run_id=$1))",
        vec![
            Parameter::Id(run_id),
            Parameter::Text(LOST_RUN_STATEMENTS_ERROR_CODE.into()),
        ],
    )
    .await?;
    let failed: BTreeSet<String> = rows
        .iter()
        .filter_map(|row| Some(row.get("node_key")?.as_str()?.to_owned()))
        .collect();
    let (transaction, writers) =
        lost_writers::<C>(transaction, (run_id, target, limit), &failed).await?;
    let blocked_by: Vec<LostRunBlock> = writers
        .into_iter()
        .filter(|(writer, _)| writer.clears_at > now)
        .map(|(writer, lost_at)| LostRunBlock {
            run_id: writer.run_id,
            node_keys: writer.node_keys,
            lost_at,
            clears_at: writer.clears_at,
            warehouse_user: writer.warehouse_user,
        })
        .collect();
    let (transaction, mut blocking) =
        still_blocking::<C>(transaction, (std::iter::once(run_id), target, limit)).await?;
    Ok((
        transaction,
        LostRunBlocks {
            blocked_by,
            blocking: blocking.pop(),
        },
    ))
}

/// Every lost run on `target` in location `location_id` whose block has not cleared, the oldest loss first.
pub(crate) async fn target_lost_run_blocks<C: RunChangeKind>(
    transaction: ControlTransaction,
    (location_id, target, limit): (Uuid, &str, StaleClaimTimeout),
) -> Result<(ControlTransaction, Vec<LostRunBlock>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT run_id FROM {prefix}runs WHERE location_id=$1 AND target=$2 \
         AND ended_at IS NOT NULL AND status IN ('failed', 'cancelled')",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
        ],
    )
    .await?;
    let runs: Vec<Uuid> = rows
        .iter()
        .filter_map(|row| row.get("run_id")?.as_str())
        .map(Uuid::parse_str)
        .collect::<Result<_, _>>()
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, mut blocks) =
        still_blocking::<C>(transaction, (runs.into_iter(), target, limit)).await?;
    blocks.sort_by_key(|block| (block.lost_at, block.run_id));
    Ok((transaction, blocks))
}

/// Those of `runs` on `target` the scheduler ended as lost, never confirmed stopped, that still block nodes whose block has not cleared, each with those nodes.
async fn still_blocking<C: RunChangeKind>(
    transaction: ControlTransaction,
    (runs, target, limit): (impl Iterator<Item = Uuid>, &str, StaleClaimTimeout),
) -> Result<(ControlTransaction, Vec<LostRunBlock>), ControlError> {
    let now = transaction.now;
    let (transaction, ended) = recorded(transaction, runs, &UNREPORTED_END_KEYS).await?;
    let (mut transaction, confirmed) = recorded(
        transaction,
        ended.iter().copied(),
        &[STATEMENTS_CONFIRMED_STOPPED_KEY],
    )
    .await?;
    let mut blocks: Vec<LostRunBlock> = Vec::new();
    for run_id in ended.difference(&confirmed).copied() {
        let owner;
        (transaction, owner) = statement_owner::<C>(transaction, run_id).await?;
        let (lost_at, clears_at) = owner.lost_and_clears_at(limit)?;
        if clears_at <= now {
            continue;
        }
        let node_keys;
        (transaction, node_keys) = blocked_nodes(transaction, (run_id, target)).await?;
        if !node_keys.is_empty() {
            blocks.push(LostRunBlock {
                run_id,
                node_keys,
                lost_at,
                clears_at,
                warehouse_user: owner.user,
            });
        }
    }
    Ok((transaction, blocks))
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
                "SELECT node_key FROM {{prefix}}run_nodes WHERE run_id=$1 AND kind='node' \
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
            Parameter::Text(EXTERNAL_WORK_ERROR_CODE.into()),
        ];
        parameters.extend(chunk.iter().map(|node| Parameter::Text((*node).clone())));
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT n.run_id, n.node_key FROM {{prefix}}run_nodes n JOIN {{prefix}}runs r ON r.run_id=n.run_id \
                 WHERE r.target=$1 AND n.run_id<>$2 AND {UNFINISHED_WRITE} \
                 AND n.node_key IN ({}) AND NOT EXISTS (\
                 SELECT 1 FROM {{prefix}}run_nodes m JOIN {{prefix}}runs q ON q.run_id=m.run_id \
                 WHERE m.node_key=n.node_key AND m.kind='node' AND m.run_id<>$2 \
                 AND q.target=r.target AND m.started_at>n.started_at)",
                Parameter::placeholders(5..=chunk.len() + 4),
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

/// The nodes ended run `run` started on `target`, never finished itself and no other run has started since: those it blocks while its statements may still write them.
pub(crate) async fn blocked_nodes(
    transaction: ControlTransaction,
    (run, target): (Uuid, &str),
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT n.node_key FROM {{prefix}}run_nodes n WHERE n.run_id=$1 AND {UNFINISHED_WRITE} \
             AND NOT EXISTS (SELECT 1 FROM {{prefix}}run_nodes m JOIN {{prefix}}runs q ON q.run_id=m.run_id \
             WHERE m.node_key=n.node_key AND m.kind='node' AND m.run_id<>$1 \
             AND q.target=$2 AND m.started_at>n.started_at)"
        ),
        vec![
            Parameter::Id(run),
            Parameter::Text(target.to_owned()),
            Parameter::Text(WORKER_LOST_ERROR_CODE.into()),
            Parameter::Text(EXTERNAL_WORK_ERROR_CODE.into()),
        ],
    )
    .await?;
    Ok((
        transaction,
        rows.iter()
            .filter_map(|row| Some(row.get("node_key")?.as_str()?.to_owned()))
            .collect(),
    ))
}

/// Those of `runs` with an event recorded under one of `keys` and the run's claim.
pub(crate) async fn recorded(
    mut transaction: ControlTransaction,
    runs: impl Iterator<Item = Uuid>,
    keys: &[&str],
) -> Result<(ControlTransaction, BTreeSet<Uuid>), ControlError> {
    let mut events: BTreeMap<String, Uuid> = BTreeMap::new();
    for run in runs {
        for key in keys {
            events.insert(
                Uuid::new_v5(&claim_id(run), key.as_bytes()).to_string(),
                run,
            );
        }
    }
    let mut found: BTreeSet<Uuid> = BTreeSet::new();
    let ids: Vec<&String> = events.keys().collect();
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
        found.extend(
            rows.iter()
                .filter_map(|row| events.get(row.get("event_id")?.as_str()?).copied()),
        );
    }
    Ok((transaction, found))
}

/// What a lost run's worker reported about its statements, and when the scheduler ended it.
#[derive(Default)]
struct StatementOwner {
    user: Option<String>,
    untagged: u32,
    warehouse_deadline: Option<DateTime<Utc>>,
    ended_at: Option<DateTime<Utc>>,
}

impl StatementOwner {
    /// When the scheduler ended the run, and when its block clears by itself under `limit`.
    fn lost_and_clears_at(
        &self,
        limit: StaleClaimTimeout,
    ) -> Result<(DateTime<Utc>, DateTime<Utc>), ControlError> {
        let ended_at = self
            .ended_at
            .ok_or_else(|| ControlError::Invalid("a lost run has no end time".into()))?;
        Ok((
            ended_at,
            block_clears_at(ended_at, self.warehouse_deadline, limit),
        ))
    }
}

/// The warehouse user and deadline `run`'s worker reported, the most statements it reported sending without its tag, and when it ended.
async fn statement_owner<C: RunChangeKind>(
    transaction: ControlTransaction,
    run: Uuid,
) -> Result<(ControlTransaction, StatementOwner), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT payload FROM recall_events WHERE event_id IN ($1, $2) OR (invocation_id=$3 AND event_type=$4)",
        vec![
            Parameter::Text(Uuid::new_v5(&claim_id(run), WAREHOUSE_USER_KEY.as_bytes()).to_string()),
            Parameter::Text(
                Uuid::new_v5(&claim_id(run), WAREHOUSE_DEADLINE_KEY.as_bytes()).to_string(),
            ),
            Parameter::Text(format!("scheduler/{run}")),
            Parameter::Text(UNTAGGED_STATEMENTS_EVENT.into()),
        ],
    )
    .await?;
    let mut owner = StatementOwner::default();
    for row in &rows {
        let Some(change) = C::stored(row.get("payload").unwrap_or(&serde_json::Value::Null))?
        else {
            continue;
        };
        match change.view() {
            ChangeView::WarehouseUser { user } => owner.user = Some(user.to_owned()),
            ChangeView::UntaggedStatements { count } => {
                owner.untagged = owner.untagged.max(count);
            }
            ChangeView::WarehouseDeadline { at } => owner.warehouse_deadline = Some(at),
            _ => {}
        }
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT ended_at FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(run)],
    )
    .await?;
    owner.ended_at = rows
        .first()
        .and_then(|row| row.get("ended_at"))
        .filter(|value| !value.is_null())
        .map(|value| serde_json::from_value(value.clone()))
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok((transaction, owner))
}

use dagnet_server::launchers::constants::UNREPORTED_END_KEYS;
