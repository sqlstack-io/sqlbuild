//! Reserve a claimed run's pool slots all or none, then take each free node it writes and wait in claim order for the rest.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use serde_json::json;
use sqlbuild_recall::schema::models::ColumnType;
use uuid::Uuid;

use crate::declarations::models::PoolSlots;
use crate::runs::_helpers::groups::admission::{file_slot_key, limit_waiters, slot_key};
use crate::runs::_helpers::groups::selection::not_waited_for;
use crate::runs::_helpers::lifecycle::events::append_run_event;
use crate::runs::_helpers::lifecycle::unreadable::{
    decode_failure, fail_unreadable_record, logged_unreadable_records, unreadable_run_id,
};
use crate::runs::constants::{
    NODE_WAITS_CLEARED_EVENT, NODE_WAITS_EVENT, NODES_PER_STATEMENT, NOT_WAITED_FOR_KEY,
    RUN_CLAIMED_EVENT,
};
use crate::runs::models::{
    LimitWaiter, NodeWait, QueueCandidate, RunClaim, RunDispatch, RunOrigin, RunRequest,
};
use crate::scheduler::main::check_lease::check_lease;
use crate::scheduler::models::SchedulerLease;
use crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files;
use crate::store::errors::ControlError;
use crate::store::main::commit::commit;
use crate::store::main::{
    begin::begin, decode_row::decode_row, query::query, query_records::query_records,
};
use crate::store::models::{
    ControlStore, ControlTransaction, LeaseStep, Parameter, TransactionMode,
};
use crate::store::types::Row;

/// Queued candidates with their local database file and whether their parent still awaits admission, plus records that failed to decode.
pub(crate) type QueuedPage = (
    Vec<(QueueCandidate, Option<String>, bool)>,
    Option<(Uuid, String)>,
);

/// Read up to the first addressable decode failure so later corrupt records cannot delay higher-priority work.
pub(crate) async fn queued_page(
    transaction: ControlTransaction,
    after: Option<&QueueCandidate>,
    dispatch: RunDispatch<'_>,
) -> Result<(ControlTransaction, QueuedPage), ControlError> {
    let locking = if transaction.is_postgres() {
        " FOR UPDATE OF r SKIP LOCKED"
    } else {
        ""
    };
    let (transaction, rows) = query(transaction,
            &format!("SELECT r.run_id, r.request_json, r.queued_at, p.run_id AS waiting_parent \
             FROM sqb_runs r LEFT JOIN sqb_runs p ON p.run_id=r.parent_run_id AND p.kind='group' AND p.status='queued' \
             WHERE r.status='queued' AND r.kind<>'group' AND r.cancel_requested_at IS NULL \
             AND r.worker_instance IS NULL \
             AND ($4 IS NULL OR (r.location_id=$4 AND r.target=$5)) \
             AND ($1 IS NULL OR r.priority<$1 OR (r.priority=$1 AND (r.queued_at>$2 OR (r.queued_at=$2 AND r.run_id>$3)))) \
             ORDER BY r.priority DESC, r.queued_at, r.run_id LIMIT 100{locking}"),
            vec![after.map_or(Parameter::Null(ColumnType::Integer), |value| Parameter::Integer(value.request_json.priority)),
                Parameter::OptionalTime(after.map(|value| value.queued_at)),
                Parameter::OptionalId(after.map(|value| value.request_json.run_id)),
                Parameter::OptionalId(dispatch.scope.map(|(location, _)| location)),
                Parameter::OptionalText(dispatch.scope.map(|(_, target)| target.to_owned()))]).await?;
    let mut page: Vec<(QueueCandidate, bool)> = Vec::with_capacity(rows.len());
    let mut unreadable = None;
    for row in rows {
        let key = row.clone();
        match decode_row::<QueueCandidate>(row) {
            Ok(candidate) => {
                let waiting = candidate
                    .request_json
                    .parent_run_id
                    .is_some_and(|parent| key["waiting_parent"] == parent.to_string());
                page.push((candidate, waiting));
            }
            Err(error) => {
                let detail = decode_failure(error);
                if let Some(run_id) = unreadable_run_id(&key, &detail) {
                    if page.is_empty() {
                        unreadable = Some((run_id, detail));
                    }
                    break;
                }
            }
        }
    }
    let snapshots: BTreeSet<_> = page
        .iter()
        .filter(|(_, waiting)| !waiting)
        .map(|(candidate, _)| candidate.request_json.snapshot_id)
        .collect();
    let (transaction, files) = snapshot_database_files(transaction, &snapshots).await?;
    let page: Vec<(QueueCandidate, Option<String>, bool)> = page
        .into_iter()
        .map(|(candidate, waiting)| {
            let file = files.get(&candidate.request_json.snapshot_id).cloned();
            (candidate, file, waiting)
        })
        .collect();
    Ok((transaction, (page, unreadable)))
}

/// Write claims never block admission; occupied slots above a lowered limit still count, and group children use a parent's slot one at a time. The target's local database `file` is a slot of one for the whole location, which a group's members also take one at a time. A rerun or retry starts while another run of its job is running.
pub(crate) async fn reserve_claims(
    mut transaction: ControlTransaction,
    request: &RunRequest,
    caps: &BTreeMap<String, NonZeroU32>,
    file: Option<&str>,
) -> Result<(ControlTransaction, bool), ControlError> {
    if let Some(job_key) = request
        .job_key
        .as_ref()
        .filter(|_| request.origin != RunOrigin::Rerun)
    {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT r.run_id FROM sqb_runs r \
             WHERE r.location_id=$1 AND r.target=$2 AND r.job_key=$3 \
             AND (r.worker_instance IS NOT NULL OR (r.kind='group' AND r.status='running')) LIMIT 1",
            vec![
                Parameter::Id(request.location_id),
                Parameter::Text(request.target.clone()),
                Parameter::Text(job_key.clone()),
            ],
        )
        .await?;
        if !rows.is_empty() {
            return Ok((transaction, false));
        }
    }
    let mut siblings_hold: BTreeSet<String> = BTreeSet::new();
    if let Some(parent_id) = request.parent_run_id {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT request_json FROM sqb_runs WHERE parent_run_id=$1 AND run_id<>$2 AND worker_instance IS NOT NULL",
            vec![Parameter::Id(parent_id), Parameter::Id(request.run_id)],
        )
        .await?;
        for row in rows {
            let sibling: RunRequest = serde_json::from_value(row["request_json"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            siblings_hold.extend(sibling.pools.keys().map(|pool| slot_key(&sibling, pool)));
            siblings_hold.extend(file.map(|file| file_slot_key(sibling.location_id, file)));
        }
    }
    let mut slots: Vec<(String, PoolSlots, Option<&NonZeroU32>)> = request
        .pools
        .iter()
        .map(|(pool, slots)| (slot_key(request, pool), *slots, caps.get(pool)))
        .collect();
    slots.extend(file.map(|file| {
        let one = NonZeroU32::MIN;
        (
            file_slot_key(request.location_id, file),
            PoolSlots {
                amount: one,
                limit: one,
            },
            None,
        )
    }));
    for (key, slots, cap) in slots {
        if let Some(parent_id) = request.parent_run_id {
            let inherited;
            (transaction, inherited) = query(
                transaction,
                "SELECT slot FROM sqb_concurrency_slots WHERE group_key=$1 AND run_id=$2",
                vec![Parameter::Text(key.clone()), Parameter::Id(parent_id)],
            )
            .await?;
            if !inherited.is_empty() {
                if siblings_hold.contains(&key) {
                    return Ok((transaction, false));
                }
                continue;
            }
        }
        let occupied;
        (transaction, occupied) = query(
            transaction,
            "SELECT slot FROM sqb_concurrency_slots WHERE group_key=$1 ORDER BY slot",
            vec![Parameter::Text(key.clone())],
        )
        .await?;
        let Some(free) = free_slots(&occupied, effective_slots(slots, cap)) else {
            return Ok((transaction, false));
        };
        for slot in free {
            let inserted;
            (transaction, inserted) = query(
                transaction,
                "INSERT INTO sqb_concurrency_slots (group_key, slot, run_id) VALUES ($1,$2,$3) \
                 ON CONFLICT (group_key, slot) DO NOTHING RETURNING slot",
                vec![
                    Parameter::Text(key.clone()),
                    Parameter::Integer(slot),
                    Parameter::Id(request.run_id),
                ],
            )
            .await?;
            if inserted.is_empty() {
                return Ok((transaction, false));
            }
        }
    }
    Ok((transaction, true))
}

/// The run's amount and the pool's limit, lowered to the server's cap; above the cap a run takes the whole pool.
fn effective_slots(slots: PoolSlots, cap: Option<&NonZeroU32>) -> (u32, u32) {
    let limit = cap.map_or(slots.limit, |cap| slots.limit.min(*cap)).get();
    (slots.amount.get().min(limit), limit)
}

/// `amount` slot numbers free below `limit`, or `None` when the pool lacks room; slots above a lowered limit still count.
fn free_slots(occupied: &[Row], (amount, limit): (u32, u32)) -> Option<Vec<i64>> {
    let taken: BTreeSet<i64> = occupied
        .iter()
        .filter_map(|row| row.get("slot").and_then(serde_json::Value::as_i64))
        .collect();
    if taken.len() + amount as usize > limit as usize {
        return None;
    }
    let free: Vec<i64> = (1..=i64::from(limit))
        .filter(|slot| !taken.contains(slot))
        .take(amount as usize)
        .collect();
    (free.len() == amount as usize).then_some(free)
}

/// The job key of the group run `request` is a member of, if its parent is one.
pub(crate) async fn job_group_key(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, Option<String>), ControlError> {
    let Some(parent) = request.parent_run_id else {
        return Ok((transaction, None));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT job_key FROM sqb_runs WHERE run_id=$1 AND kind='group'",
        vec![Parameter::Id(parent)],
    )
    .await?;
    let key: Option<String> = rows
        .first()
        .and_then(|row| row.get("job_key"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Ok((transaction, key))
}

/// The ID of `run_id`'s claim, the one every run gets; its worker's events take their IDs from it.
pub(crate) fn claim_id(run_id: Uuid) -> Uuid {
    Uuid::new_v5(&run_id, b"run_claimed")
}

/// Claim `starting`, the start of queued `request`, and commit: a member moved to a newer version gets that version's node set, which a run page holding an older version reads whole.
pub(crate) async fn committed_claim(
    transaction: ControlTransaction,
    (request, starting): (&RunRequest, RunRequest),
    lease: &SchedulerLease,
) -> Result<RunClaim, ControlError> {
    let refrozen = starting.snapshot_id != request.snapshot_id;
    let (mut transaction, claim) = publish_claim(transaction, starting).await?;
    if refrozen {
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET node_set_storage_id=last_event_storage_id WHERE run_id=$1",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
    }
    let (transaction, _) = query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "claiming the next run",
                run_id: None,
            },
        )
        .await?,
    )
    .await?;
    Ok(claim)
}

/// Publish ownership once its slots are reserved, then take its nodes in the order runs are claimed.
pub(crate) async fn publish_claim(
    transaction: ControlTransaction,
    request: RunRequest,
) -> Result<(ControlTransaction, RunClaim), ControlError> {
    let (transaction, job_group_key) = job_group_key(transaction, &request).await?;
    let claim = RunClaim {
        claim_id: claim_id(request.run_id),
        request,
        job_group_key,
    };
    let now = transaction.now;
    let (transaction, claimed) = query(
        transaction,
        "UPDATE sqb_runs SET worker_instance=$2, claimed_at=$3, last_heartbeat_at=$3 \
         WHERE run_id=$1 AND worker_instance IS NULL RETURNING run_id",
        vec![
            Parameter::Id(claim.request.run_id),
            Parameter::Id(claim.claim_id),
            Parameter::Time(now),
        ],
    )
    .await?;
    if claimed.is_empty() {
        return Err(ControlError::Invalid("run is already claimed".into()));
    }
    let (transaction, excluded) = not_waited_for(transaction, &claim.request).await?;
    let mut payload = json!({"claim": claim});
    if !excluded.is_empty() {
        payload[NOT_WAITED_FOR_KEY] = json!(excluded);
    }
    let (transaction, claimed) = append_run_event(
        transaction,
        (claim.request.run_id, claim.claim_id),
        RUN_CLAIMED_EVENT,
        payload,
    )
    .await?;
    let (transaction, waits) = reserve_nodes(transaction, &claim.request, claimed).await?;
    let (transaction, cursor) = if waits.is_empty() {
        (transaction, claimed)
    } else {
        append_run_event(
            transaction,
            (
                claim.request.run_id,
                Uuid::new_v5(&claim.claim_id, NODE_WAITS_EVENT.as_bytes()),
            ),
            NODE_WAITS_EVENT,
            json!({"waits": waits}),
        )
        .await?
    };
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET last_event_storage_id=$1 WHERE run_id=$2",
        vec![
            Parameter::Integer(cursor),
            Parameter::Id(claim.request.run_id),
        ],
    )
    .await?;
    Ok((transaction, claim))
}

/// Take free nodes and wait, in `claimed` order, for held ones; each wait names its holder when it shares the run's location.
async fn reserve_nodes(
    mut transaction: ControlTransaction,
    request: &RunRequest,
    claimed: i64,
) -> Result<(ControlTransaction, Vec<NodeWait>), ControlError> {
    let mut waits: Vec<NodeWait> = Vec::new();
    let nodes: Vec<&String> = request.write_set.iter().collect();
    for chunk in nodes.chunks(NODES_PER_STATEMENT) {
        let values = (3..chunk.len() + 3)
            .map(|index| format!("($1,${index},$2)"))
            .collect::<Vec<_>>()
            .join(",");
        let mut parameters = vec![
            Parameter::Text(request.target.clone()),
            Parameter::Id(request.run_id),
        ];
        parameters.extend(chunk.iter().map(|node| Parameter::Text((*node).clone())));
        let taken;
        (transaction, taken) = query(
            transaction,
            &format!(
                "INSERT INTO sqb_write_claims (target, node_key, run_id) VALUES {values} \
                 ON CONFLICT (target, node_key) DO NOTHING RETURNING node_key"
            ),
            parameters,
        )
        .await?;
        let taken: BTreeSet<&str> = taken
            .iter()
            .filter_map(|row| row.get("node_key").and_then(serde_json::Value::as_str))
            .collect();
        let held: Vec<&String> = chunk
            .iter()
            .copied()
            .filter(|node| !taken.contains(node.as_str()))
            .collect();
        if held.is_empty() {
            continue;
        }
        let mut parameters = vec![
            Parameter::Text(request.target.clone()),
            Parameter::Id(request.location_id),
        ];
        parameters.extend(held.iter().map(|node| Parameter::Text((*node).clone())));
        let order = transaction.byte_order("c.node_key");
        let holders;
        (transaction, holders) = query(
            transaction,
            &format!(
                "SELECT c.node_key, CASE WHEN r.location_id=$2 THEN c.run_id END AS run_id \
                 FROM sqb_write_claims c JOIN sqb_runs r ON r.run_id=c.run_id \
                 WHERE c.target=$1 AND c.node_key IN ({}) ORDER BY {order}",
                Parameter::placeholders(3..=held.len() + 2)
            ),
            parameters,
        )
        .await?;
        waits.extend(
            holders
                .into_iter()
                .map(decode_row)
                .collect::<Result<Vec<NodeWait>, _>>()?,
        );
        let values = (4..held.len() + 4)
            .map(|index| format!("($1,${index},$2,$3)"))
            .collect::<Vec<_>>()
            .join(",");
        let mut parameters = vec![
            Parameter::Text(request.target.clone()),
            Parameter::Id(request.run_id),
            Parameter::Integer(claimed),
        ];
        parameters.extend(held.into_iter().map(|node| Parameter::Text(node.clone())));
        (transaction, _) = query(
            transaction,
            &format!(
                "INSERT INTO sqb_write_claim_waits (target, node_key, run_id, claimed_storage_id) VALUES {values}"
            ),
            parameters,
        )
        .await?;
    }
    Ok((transaction, waits))
}

/// The nodes the run waits for while other runs hold them.
pub(crate) async fn waiting_nodes(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let sql = "SELECT node_key FROM sqb_write_claim_waits WHERE run_id=$1";
    let (transaction, waits) =
        query_records::<NodeWait>(transaction, sql, vec![Parameter::Id(run_id)]).await?;
    Ok((
        transaction,
        waits.into_iter().map(|wait| wait.node_key).collect(),
    ))
}

/// Release `nodes` the run holds or waits for, or all of them, handing each held node to its earliest waiter.
pub(crate) async fn release_nodes(
    mut transaction: ControlTransaction,
    run_id: Uuid,
    nodes: Option<&BTreeSet<String>>,
) -> Result<ControlTransaction, ControlError> {
    let chunks: Vec<Vec<&String>> = match nodes {
        Some(nodes) => nodes
            .iter()
            .collect::<Vec<_>>()
            .chunks(NODES_PER_STATEMENT)
            .map(<[&String]>::to_vec)
            .collect(),
        None => vec![Vec::new()],
    };
    for chunk in chunks {
        let filter = if nodes.is_some() {
            format!(
                " AND node_key IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            )
        } else {
            String::new()
        };
        let mut parameters = vec![Parameter::Id(run_id)];
        parameters.extend(chunk.iter().map(|node| Parameter::Text((*node).clone())));
        (transaction, _) = query(
            transaction,
            &format!("DELETE FROM sqb_write_claim_waits WHERE run_id=$1{filter}"),
            parameters.clone(),
        )
        .await?;
        let released;
        (transaction, released) = query(
            transaction,
            &format!(
                "DELETE FROM sqb_write_claims WHERE run_id=$1{filter} RETURNING target, node_key"
            ),
            parameters,
        )
        .await?;
        transaction = hand_over(transaction, run_id, &released).await?;
    }
    Ok(transaction)
}

/// Give each released node to the run that has waited for it longest, and record on each such run what it got from `from`.
async fn hand_over(
    mut transaction: ControlTransaction,
    from: Uuid,
    released: &[Row],
) -> Result<ControlTransaction, ControlError> {
    let mut cleared: BTreeMap<Uuid, Vec<NodeWait>> = BTreeMap::new();
    let mut by_target: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for row in released {
        if let (Some(target), Some(node)) = (
            row.get("target").and_then(serde_json::Value::as_str),
            row.get("node_key").and_then(serde_json::Value::as_str),
        ) {
            by_target.entry(target).or_default().push(node);
        }
    }
    for (target, nodes) in by_target {
        for chunk in nodes.chunks(NODES_PER_STATEMENT) {
            let mut parameters = vec![Parameter::Text(target.into()), Parameter::Id(from)];
            parameters.extend(chunk.iter().map(|node| Parameter::Text((*node).into())));
            let next;
            (transaction, next) = query(
                transaction,
                &format!(
                    "SELECT w.node_key, w.run_id, CASE WHEN r.location_id=(\
                     SELECT location_id FROM sqb_runs WHERE run_id=$2) THEN 1 ELSE 0 END AS shares_location \
                     FROM sqb_write_claim_waits w JOIN sqb_runs r ON r.run_id=w.run_id \
                     WHERE w.target=$1 AND w.node_key IN ({}) AND NOT EXISTS (\
                     SELECT 1 FROM sqb_write_claim_waits v WHERE v.target=w.target \
                     AND v.node_key=w.node_key AND v.claimed_storage_id<w.claimed_storage_id)",
                    Parameter::placeholders(3..=chunk.len() + 2)
                ),
                parameters,
            )
            .await?;
            for row in next {
                let (Some(node), Some(run_id)) = (
                    row.get("node_key").and_then(serde_json::Value::as_str),
                    row.get("run_id").and_then(serde_json::Value::as_str),
                ) else {
                    continue;
                };
                let run_id = Uuid::parse_str(run_id)
                    .map_err(|error| ControlError::Invalid(error.to_string()))?;
                let shares_location = row
                    .get("shares_location")
                    .and_then(serde_json::Value::as_i64)
                    == Some(1);
                cleared.entry(run_id).or_default().push(NodeWait {
                    node_key: node.to_owned(),
                    run_id: shares_location.then_some(from),
                    job_key: None,
                });
            }
            let places = Parameter::placeholders(2..=chunk.len() + 1);
            let mut parameters = vec![Parameter::Text(target.into())];
            parameters.extend(chunk.iter().map(|node| Parameter::Text((*node).into())));
            (transaction, _) = query(
                transaction,
                &format!(
                    "INSERT INTO sqb_write_claims (target, node_key, run_id) \
                     SELECT w.target, w.node_key, w.run_id FROM sqb_write_claim_waits w \
                     WHERE w.target=$1 AND w.node_key IN ({places}) AND NOT EXISTS (\
                     SELECT 1 FROM sqb_write_claim_waits v WHERE v.target=w.target \
                     AND v.node_key=w.node_key AND v.claimed_storage_id<w.claimed_storage_id)"
                ),
                parameters.clone(),
            )
            .await?;
            (transaction, _) = query(
                transaction,
                &format!(
                    "DELETE FROM sqb_write_claim_waits WHERE target=$1 AND node_key IN ({places}) \
                     AND EXISTS (SELECT 1 FROM sqb_write_claims c \
                     WHERE c.target=sqb_write_claim_waits.target \
                     AND c.node_key=sqb_write_claim_waits.node_key \
                     AND c.run_id=sqb_write_claim_waits.run_id)"
                ),
                parameters,
            )
            .await?;
        }
    }
    for (run_id, waits) in cleared {
        let mut nodes: Vec<&str> = waits.iter().map(|wait| wait.node_key.as_str()).collect();
        nodes.sort_unstable();
        let event_id = Uuid::new_v5(
            &run_id,
            format!("{NODE_WAITS_CLEARED_EVENT}\n{}", nodes.join("\n")).as_bytes(),
        );
        (transaction, _) = append_run_event(
            transaction,
            (run_id, event_id),
            NODE_WAITS_CLEARED_EVENT,
            json!({"waits": waits}),
        )
        .await?;
    }
    Ok(transaction)
}

/// Rebuild the waiter order under the current lease after every committed failure.
pub(crate) async fn begin_scan(
    store: &ControlStore,
    lease: &SchedulerLease,
    dispatch: RunDispatch<'_>,
) -> Result<(ControlTransaction, Vec<LimitWaiter>), ControlError> {
    let transaction = check_lease(
        begin(store, TransactionMode::Write).await?,
        lease,
        LeaseStep {
            name: "claiming the next run",
            run_id: None,
        },
    )
    .await?;
    limit_waiters(transaction, dispatch.eligible).await
}

/// Commit a scan without a claim, recording a bad row before releasing the writer and logging it only after commit.
pub(crate) async fn end_scan(
    mut transaction: ControlTransaction,
    lease: &SchedulerLease,
    diagnostic: Option<(Uuid, String)>,
) -> Result<(), ControlError> {
    if let Some((run_id, detail)) = &diagnostic {
        transaction = fail_unreadable_record(transaction, lease, (*run_id, detail)).await?;
    }
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "claiming the next run",
                run_id: None,
            },
        )
        .await?,
    )
    .await?;
    logged_unreadable_records(diagnostic);
    Ok(())
}
