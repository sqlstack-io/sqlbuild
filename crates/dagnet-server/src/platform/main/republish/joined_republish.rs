use crate::platform::_helpers::republish::join_event;
use crate::platform::models::{JoinedRequest, JoinedRow};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;
/// The republish `request_id` joined, wherever it was asked; `None` when it joined none.
pub async fn joined_republish(
    transaction: ControlTransaction,
    request_id: Uuid,
) -> Result<(ControlTransaction, Option<JoinedRequest>), ControlError> {
    let (transaction, rows) = query_records::<JoinedRow>(
        transaction,
        "SELECT actor, scope_json ->> 'joined_request_id' AS joined, scope_json ->> 'location_id' AS location_id, \
         scope_json ->> 'target' AS target, after_json ->> 'reason' AS reason, \
         after_json -> 'work' ->> 'requested_by' AS requested_by \
         FROM {prefix}security_audit WHERE event_id=$1",
        vec![Parameter::Id(join_event(request_id))],
    )
    .await?;
    let joined = rows.into_iter().next().map(|row| JoinedRequest {
        joined: row.joined,
        scope: (row.location_id, row.target),
        actor: row.actor,
        requested_by: row.requested_by,
        reason: row.reason,
    });
    Ok((transaction, joined))
}
