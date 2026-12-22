use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
use uuid::Uuid;
/// Keep who asked for a manual run and exactly what they sent, for retries of the same run ID.
pub async fn record_authored(
    transaction: ControlTransaction,
    context: &AuditContext,
    (run_id, request): (Uuid, &serde_json::Value),
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "UPDATE {prefix}runs SET authored_json=$1 WHERE run_id=$2",
        vec![
            Parameter::Json(json!({"actor": context.actor, "request": request})),
            Parameter::Id(run_id),
        ],
    )
    .await?;
    Ok(transaction)
}
