use crate::runs::_helpers::history::decode_failure;
use crate::runs::main::queue::unreadable_run_id::unreadable_run_id;
use crate::runs::models::QueueCandidate;
use crate::runs::types::AdmissionRequest;
use crate::runs::types::QueuedPage;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::{NullKind, Parameter};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
/// Read up to the first addressable decode failure so later corrupt records cannot delay higher-priority work.
pub async fn queued_page<R: AdmissionRequest>(
    transaction: ControlTransaction,
    after: Option<&QueueCandidate<R>>,
    scope: Option<(Uuid, &str)>,
    snapshot_database_files: impl AsyncFnOnce(
        ControlTransaction,
        &BTreeSet<Uuid>,
    ) -> Result<
        (ControlTransaction, BTreeMap<Uuid, String>),
        ControlError,
    >,
) -> Result<(ControlTransaction, QueuedPage<R>), ControlError> {
    let locking = if transaction.is_postgres() {
        " FOR UPDATE OF r SKIP LOCKED"
    } else {
        ""
    };
    let (transaction, rows) = query(transaction,
            &format!("SELECT r.run_id, r.request_json, r.queued_at, p.run_id AS waiting_parent \
             FROM {{prefix}}runs r LEFT JOIN {{prefix}}runs p ON p.run_id=r.parent_run_id AND p.kind='group' AND p.status='queued' \
             WHERE r.status='queued' AND r.kind<>'group' AND r.cancel_requested_at IS NULL \
             AND r.worker_instance IS NULL \
             AND ($4 IS NULL OR (r.location_id=$4 AND r.target=$5)) \
             AND ($1 IS NULL OR r.priority<$1 OR (r.priority=$1 AND (r.queued_at>$2 OR (r.queued_at=$2 AND r.run_id>$3)))) \
             ORDER BY r.priority DESC, r.queued_at, r.run_id LIMIT 100{locking}"),
            vec![after.map_or(Parameter::Null(NullKind::Integer), |value| Parameter::Integer(value.request_json.admission().priority)),
                Parameter::OptionalTime(after.map(|value| value.queued_at)),
                Parameter::OptionalId(after.map(|value| value.request_json.admission().run_id)),
                Parameter::OptionalId(scope.map(|(location, _)| location)),
                Parameter::OptionalText(scope.map(|(_, target)| target.to_owned()))]).await?;
    let mut page: Vec<(QueueCandidate<R>, bool)> = Vec::with_capacity(rows.len());
    let mut unreadable = None;
    for row in rows {
        let key = row.clone();
        match decode_row::<QueueCandidate<R>>(row) {
            Ok(candidate) => {
                let waiting = candidate
                    .request_json
                    .admission()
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
        .map(|(candidate, _)| candidate.request_json.admission().snapshot_id)
        .collect();
    let (transaction, files) = snapshot_database_files(transaction, &snapshots).await?;
    let page: Vec<(QueueCandidate<R>, Option<String>, bool)> = page
        .into_iter()
        .map(|(candidate, waiting)| {
            let file = files
                .get(&candidate.request_json.admission().snapshot_id)
                .cloned();
            (candidate, file, waiting)
        })
        .collect();
    Ok((transaction, (page, unreadable)))
}
