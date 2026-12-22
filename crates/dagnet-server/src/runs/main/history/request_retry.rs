use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::{Value, json};
use uuid::Uuid;
/// Check the original authored request before reading mutable publication pointers or outcomes.
pub async fn request_retry(
    transaction: ControlTransaction,
    context: &AuditContext,
    (run_id, request): (Uuid, &serde_json::Value),
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, previous) = query(
        transaction,
        "SELECT authored_json FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(previous) = previous.first() else {
        return Ok((transaction, false));
    };
    if current_spelling(previous["authored_json"].clone())
        != json!({"actor": context.actor, "request": request})
    {
        return Err(ControlError::Invalid(
            "run ID already has different request content".into(),
        ));
    }
    Ok((transaction, true))
}

/// A stored authored request as this release writes it; member retries stored before the `job_group` rename say `group_run_id`.
fn current_spelling(mut authored: Value) -> Value {
    if let Some(request) = authored.get_mut("request").and_then(Value::as_object_mut)
        && let Some(group_run_id) = request.remove("group_run_id")
    {
        request.insert("job_group_run_id".into(), group_run_id);
    }
    authored
}
