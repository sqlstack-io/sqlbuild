use crate::platform::_helpers::republish::join_event;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use serde_json::json;
use uuid::Uuid;
/// Record `request` as joining the waiting republish `joined`, with its own reason and caller.
pub async fn join_republish(
    transaction: ControlTransaction,
    context: &AuditContext,
    (location_id, target): (Uuid, &str),
    (request_id, joined, request): (Uuid, Uuid, &impl serde::Serialize),
) -> Result<ControlTransaction, ControlError> {
    append_audit(
        transaction,
        context,
        (join_event(request_id), "location.work_joined"),
        (
            json!({
                "location_id": location_id,
                "target": target,
                "request_id": request_id,
                "joined_request_id": joined,
            }),
            json!(null),
            json!(request),
        ),
    )
    .await
}
