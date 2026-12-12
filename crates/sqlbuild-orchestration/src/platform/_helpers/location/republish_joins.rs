//! A republish asked for while another of its target waits unclaimed joins that one, so a burst of requests costs one compile: the joining request's reason and caller go to the audit log, and its ID reads back the republish it joined.

use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::AuditContext;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::LocationWorkRequest;
use crate::store::errors::ControlError;
use crate::store::main::query_records::query_records;
use crate::store::models::{ControlTransaction, Parameter};

#[derive(Deserialize)]
struct JoinedRow {
    actor: String,
    joined: Uuid,
    reason: String,
}

#[derive(Deserialize)]
struct WaitingRow {
    request_id: Uuid,
}

/// The audit event recording that `request_id` joined another republish; one per request ID, so a resent request finds it.
fn join_event(request_id: Uuid) -> Uuid {
    Uuid::new_v5(&request_id, b"location-work-joined")
}

/// The republish of the location's target that `request_id` joined, with the actor and reason it was asked with; `None` when it joined none there.
pub(crate) async fn joined_republish(
    transaction: ControlTransaction,
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<(ControlTransaction, Option<(Uuid, String, String)>), ControlError> {
    let (transaction, rows) = query_records::<JoinedRow>(
        transaction,
        "SELECT actor, scope_json ->> 'joined_request_id' AS joined, after_json ->> 'reason' AS reason \
         FROM sqb_security_audit WHERE event_id=$1 AND scope_json ->> 'location_id'=$2 AND scope_json ->> 'target'=$3",
        vec![
            Parameter::Id(join_event(request_id)),
            Parameter::Text(location_id.to_string()),
            Parameter::Text(target.to_owned()),
        ],
    )
    .await?;
    let joined = rows
        .into_iter()
        .next()
        .map(|row| (row.joined, row.actor, row.reason));
    Ok((transaction, joined))
}

/// The oldest republish of the target that no location has claimed, finished, let expire or stalled on; a request arriving now joins it.
pub(crate) async fn waiting_republish(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Option<Uuid>), ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query_records::<WaitingRow>(
        transaction,
        "SELECT request_id FROM sqb_location_work \
         WHERE location_id=$1 AND target=$2 AND claim_id IS NULL AND completed_at IS NULL AND expires_at>$3 \
         AND request_json->'work'->>'kind'='republish' ORDER BY requested_at, request_id LIMIT 1",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
            Parameter::Time(now),
        ],
    )
    .await?;
    let Some(request_id) = rows.into_iter().next().map(|row| row.request_id) else {
        return Ok((transaction, None));
    };
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
    let waiting = stored.is_some_and(|stored| stored.stalled == 0);
    Ok((transaction, waiting.then_some(request_id)))
}

/// Record `request` as joining the waiting republish `joined`, with its own reason and caller.
pub(crate) async fn join_republish(
    transaction: ControlTransaction,
    context: &AuditContext,
    (request, joined): (&LocationWorkRequest, Uuid),
) -> Result<ControlTransaction, ControlError> {
    append_audit(
        transaction,
        context,
        (join_event(request.request_id), "location.work_joined"),
        (
            json!({
                "location_id": request.location_id,
                "target": request.target,
                "request_id": request.request_id,
                "joined_request_id": joined,
            }),
            json!(null),
            json!(request),
        ),
    )
    .await
}
