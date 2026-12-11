//! A request the server refused a location is audited as that location, so its health can say why.

use std::net::IpAddr;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::AuditContext;
use crate::store::errors::ControlError;
use crate::store::main::commit::commit;
use crate::store::models::ControlTransaction;

/// Appends refusal `action` of `location_id` with its `scope` and `after` facts, attributed to the location's token and the refused request, then commits.
pub(crate) async fn audit_location_refusal(
    transaction: ControlTransaction,
    (location_id, (request_id, ip_address)): (Uuid, (Uuid, Option<IpAddr>)),
    (action, scope, after): (&str, Value, Value),
) -> Result<(), ControlError> {
    let context = AuditContext {
        actor: format!("location:{location_id}"),
        granting_role: "location-token".into(),
        request_id,
        ip_address,
    };
    let transaction = append_audit(
        transaction,
        &context,
        (Uuid::now_v7(), action),
        (scope, json!(null), after),
    )
    .await?;
    commit(transaction).await
}
