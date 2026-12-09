//! A location refused for running another SQLBuild release is audited under the location, so its page can say why it stopped checking in.

use serde_json::json;
use uuid::Uuid;

use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::AuditContext;
use crate::platform::constants::RELEASE_REFUSED;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

/// Records that `location_id`, naming release `client` or none, was refused for `reason`.
pub(crate) async fn record_release_refusal(
    store: &ControlStore,
    context: &AuditContext,
    (location_id, client, reason): (Uuid, Option<&str>, &str),
) -> Result<(), ControlError> {
    let context = AuditContext {
        actor: format!("location:{location_id}"),
        granting_role: "location-token".into(),
        ..context.clone()
    };
    let transaction = append_audit(
        begin(store, TransactionMode::Write).await?,
        &context,
        (Uuid::now_v7(), RELEASE_REFUSED),
        (
            json!({"location_id": location_id}),
            json!(null),
            json!({"allowed": false, "client_version": client, "reason": reason}),
        ),
    )
    .await?;
    commit(transaction).await
}
