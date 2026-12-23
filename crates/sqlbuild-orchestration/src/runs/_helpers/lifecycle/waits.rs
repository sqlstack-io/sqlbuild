//! Why queued runs wait, read with the admission rules the scheduler claims by; it reserves nothing.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::admission::limit_waiters;
use crate::run_core::runs::_helpers::groups::context::held_group;
use crate::run_core::runs::_helpers::groups::selection::group_child_waits;
use crate::run_core::runs::models::{
    QueueHolder, RunOrigin, RunQueueState, RunningJob, WaitingNode,
};
use crate::runs::models::{JobGroupContext, RunRecord};
use crate::runs::types::QueueCandidate;
use dagnet_server::groups::models::QueueWait;
use dagnet_server::runs::main::queue::earlier_waiters::earlier_waiters;
use dagnet_server::runs::main::queue::readable_rows::readable_rows;
use dagnet_server::runs::main::queue::slot_file::slot_file;
use dagnet_server::runs::main::queue::slot_pool::slot_pool;
use dagnet_server::runs::models::LimitWaiter;
use dagnet_server::runs::models::NodeWait;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// Set each run's position and waits; `runs` are this scope's queued runs in claim order. Each group is read once, however many of its members wait. A queued row that doesn't decode has no place here; its listing names it.
pub(crate) async fn queue_states(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let scope = vec![Parameter::Id(location_id), Parameter::Text(target.into())];
    let (transaction, waiters) =
        limit_waiters::<crate::runs::models::SqlRunHost>(transaction, None).await?;
    let (transaction, rows) = query(transaction,
        "SELECT r.request_json, r.queued_at FROM {prefix}runs r WHERE r.status='queued' AND r.worker_instance IS NULL AND r.location_id=$1 AND r.target=$2",
        scope.clone()).await?;
    let candidates: BTreeMap<Uuid, QueueCandidate> = readable_rows::<QueueCandidate>(rows)?
        .into_iter()
        .map(|run| (run.request_json.run_id, run))
        .collect();
    let (transaction, rows) = query(
        transaction,
        "SELECT s.group_key AS held, CASE WHEN r.location_id=$1 AND r.target=$2 THEN s.run_id END AS run_id \
         FROM {prefix}concurrency_slots s LEFT JOIN {prefix}runs r ON r.run_id=s.run_id",
        scope.clone(),
    )
    .await?;
    let slots: Vec<QueueHolder> = decoded(rows)?;
    let (mut transaction, rows) = query(transaction,
        "SELECT r.run_id, r.job_key FROM {prefix}runs r WHERE r.location_id=$1 AND r.target=$2 AND r.job_key IS NOT NULL \
         AND (r.worker_instance IS NOT NULL OR (r.kind='group' AND r.status='running'))",
        scope).await?;
    let running: Vec<RunningJob> = decoded(rows)?;
    let mut groups: BTreeMap<Uuid, JobGroupContext> = BTreeMap::new();
    for (position, run) in (1..).zip(runs.iter_mut()) {
        let Some(candidate) = candidates.get(&run.run_id) else {
            continue;
        };
        let request = &candidate.request_json;
        let mut waits: Vec<QueueWait> = Vec::new();
        if let Some(parent_id) = request.parent_run_id {
            (transaction, groups) =
                held_group::<crate::runs::models::SqlRunHost>(transaction, parent_id, groups)
                    .await?;
            waits = group_child_waits::<crate::runs::models::SqlRunHost>(
                &groups[&parent_id],
                request,
                transaction.now,
            )?;
        }
        if let Some(retry) = request.retry.filter(|_| !request.due(transaction.now)) {
            waits.push(QueueWait::RetryDelay {
                attempt: retry.attempt,
                due_at: retry.not_before,
            });
        }
        waits.extend(
            running
                .iter()
                .filter(|job| {
                    request.origin != RunOrigin::Rerun
                        && job.run_id != request.run_id
                        && request.job_key.as_deref() == Some(job.job_key.as_str())
                })
                .map(|job| QueueWait::JobRunning { run_id: job.run_id }),
        );
        let limits: BTreeSet<String> = waiters
            .iter()
            .find(|waiter| waiter.run_id == request.run_id)
            .map(|waiter| waiter.limits.clone())
            .unwrap_or_default();
        waits.extend(held_limits(&slots, (request.run_id, &limits)));
        waits.extend(earlier_runs(&waiters, (candidate, &limits), &candidates));
        run.queue = Some(RunQueueState { position, waits });
    }
    Ok(transaction)
}

/// Set what each listed run waits to write and the run and job holding it, in one statement for the scope however many nodes wait.
pub(crate) async fn node_waits(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let order = transaction.byte_order("w.node_key");
    let (transaction, rows) = query(transaction,
        &format!("SELECT w.run_id, w.node_key, CASE WHEN h.location_id=r.location_id AND h.target=r.target THEN c.run_id END AS holder, \
         CASE WHEN h.location_id=r.location_id AND h.target=r.target THEN h.job_key END AS holder_job \
         FROM {{prefix}}write_claim_waits w JOIN {{prefix}}runs r ON r.run_id=w.run_id \
         JOIN {{prefix}}write_claims c ON c.target=w.target AND c.node_key=w.node_key JOIN {{prefix}}runs h ON h.run_id=c.run_id \
         WHERE r.location_id=$1 AND r.target=$2 ORDER BY w.run_id, {order}"),
        vec![Parameter::Id(location_id), Parameter::Text(target.into())]).await?;
    let mut waits: BTreeMap<Uuid, Vec<NodeWait>> = BTreeMap::new();
    for row in decoded::<WaitingNode>(rows)? {
        waits.entry(row.run_id).or_default().push(NodeWait {
            node_key: row.node_key,
            run_id: row.holder,
            job_key: row.holder_job,
        });
    }
    for run in runs.iter_mut() {
        run.waiting_for = waits.remove(&run.run_id).unwrap_or_default();
    }
    Ok(transaction)
}

fn decoded<T: serde::de::DeserializeOwned>(rows: Vec<Row>) -> Result<Vec<T>, ControlError> {
    rows.into_iter().map(decode_row).collect()
}

/// Each limit this run takes whose slots running runs hold. A pool's slots belong to one location and target; a database file's to the location, whose holders in other targets are not named.
fn held_limits(
    slots: &[QueueHolder],
    (run_id, limits): (Uuid, &BTreeSet<String>),
) -> Vec<QueueWait> {
    let mut waits: Vec<QueueWait> = Vec::new();
    for limit in limits {
        let mut held = false;
        let mut holders: Vec<Uuid> = Vec::new();
        for slot in slots {
            if &slot.held != limit || slot.run_id == Some(run_id) {
                continue;
            }
            held = true;
            if let Some(holder) = slot.run_id.filter(|holder| !holders.contains(holder)) {
                holders.push(holder);
            }
        }
        if !held {
            continue;
        }
        waits.push(match slot_file(limit) {
            Some(file) => QueueWait::DatabaseFile {
                file: file.to_owned(),
                holders,
            },
            None => QueueWait::PoolFull {
                pool: slot_pool(limit).to_owned(),
                holders,
            },
        });
    }
    waits
}

/// The first earlier waiter on each shared limit; one queued outside this scope is not named.
fn earlier_runs(
    waiters: &[LimitWaiter],
    (candidate, limits): (&QueueCandidate, &BTreeSet<String>),
    here: &BTreeMap<Uuid, QueueCandidate>,
) -> Vec<QueueWait> {
    let mut ahead: BTreeSet<&String> = BTreeSet::new();
    let mut waits: Vec<QueueWait> = Vec::new();
    for (waiter, limit) in earlier_waiters(waiters, candidate, limits) {
        if ahead.insert(limit) {
            let run_id: Option<Uuid> = here.contains_key(&waiter.run_id).then_some(waiter.run_id);
            waits.push(match slot_file(limit) {
                Some(file) => QueueWait::EarlierFileRun {
                    run_id,
                    file: file.to_owned(),
                },
                None => QueueWait::EarlierRun {
                    run_id,
                    pool: slot_pool(limit).to_owned(),
                },
            });
        }
    }
    waits
}
