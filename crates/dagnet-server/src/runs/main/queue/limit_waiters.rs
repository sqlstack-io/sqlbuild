use crate::runs::main::queue::{admission_limits::admission_limits, readable_rows::readable_rows};
use crate::runs::models::LimitWaiter;
use crate::runs::models::QueueCandidate;
use crate::runs::types::AdmissionRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
/// Queued top-level runs in dispatchable scopes, with the limits each will take. A run whose stored record doesn't decode waits for nothing and holds no one back: claiming fails it, and the queue view names it.
pub async fn limit_waiters<R: AdmissionRequest>(
    transaction: ControlTransaction,
    eligible: Option<&BTreeSet<(Uuid, String)>>,
    snapshot_database_files: impl AsyncFnOnce(
        ControlTransaction,
        &BTreeSet<Uuid>,
    ) -> Result<
        (ControlTransaction, BTreeMap<Uuid, String>),
        ControlError,
    >,
) -> Result<(ControlTransaction, Vec<LimitWaiter>), ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query(transaction,
        "SELECT r.request_json, r.queued_at FROM {prefix}runs r WHERE r.status='queued' AND r.parent_run_id IS NULL \
         AND r.cancel_requested_at IS NULL AND r.worker_instance IS NULL",
        vec![]).await?;
    let waiting: Vec<QueueCandidate<R>> = readable_rows::<QueueCandidate<R>>(rows)?
        .into_iter()
        .filter(|run| run.request_json.ready_at(now))
        .filter(|run| {
            eligible.is_none_or(|scopes| {
                scopes.contains(&(
                    run.request_json.admission().location_id,
                    run.request_json.admission().target.to_owned(),
                ))
            })
        })
        .collect();
    let (transaction, rows) = query(
        transaction,
        "SELECT c.request_json FROM {prefix}runs c JOIN {prefix}runs p ON p.run_id=c.parent_run_id \
         WHERE p.kind='group' AND p.status='queued' AND p.cancel_requested_at IS NULL",
        vec![],
    )
    .await?;
    let snapshots: BTreeSet<Uuid> = waiting
        .iter()
        .map(|run| run.request_json.admission().snapshot_id)
        .collect();
    let (transaction, files) = snapshot_database_files(transaction, &snapshots).await?;
    let mut children: BTreeMap<Uuid, Vec<R>> = BTreeMap::new();
    for row in rows {
        let Ok(child) = serde_json::from_value::<R>(row["request_json"].clone()) else {
            continue;
        };
        if let Some(parent) = child.admission().parent_run_id {
            children.entry(parent).or_default().push(child);
        }
    }
    let waiters: Vec<LimitWaiter> = waiting
        .into_iter()
        .map(|run| {
            let request = &run.request_json;
            let members = if request.admission().group {
                children
                    .get(&request.admission().run_id)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
            } else {
                &[]
            };
            LimitWaiter {
                rank: run.rank(),
                run_id: request.admission().run_id,
                limits: admission_limits(
                    request,
                    members,
                    files
                        .get(&request.admission().snapshot_id)
                        .map(String::as_str),
                ),
            }
        })
        .collect();
    Ok((transaction, waiters))
}
