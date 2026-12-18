//! Security changes and their audit records commit together, without bearer material.

use serde_json::Value;
use uuid::Uuid;

use crate::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter, TransactionMode};

/// A read's record goes in a write of its own once the read ends; the caller commits it before answering.
pub(crate) async fn append_audit(
    transaction: ControlTransaction,
    context: &AuditContext,
    (event_id, action): (Uuid, &str),
    (scope, before, after): (Value, Value, Value),
) -> Result<ControlTransaction, ControlError> {
    if context.actor.trim().is_empty() || context.granting_role.trim().is_empty() {
        return Err(ControlError::Invalid(
            "audit actor and granting role are required".into(),
        ));
    }
    let transaction = if transaction.mode == TransactionMode::Read {
        let store = transaction.store.clone();
        commit(transaction).await?;
        begin(&store, TransactionMode::Write).await?
    } else {
        transaction
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT COALESCE(MAX(storage_id),0) AS last_storage_id FROM {prefix}security_audit",
        vec![],
    )
    .await?;
    let storage_id = rows
        .first()
        .and_then(|row| row["last_storage_id"].as_i64())
        .and_then(|last| last.checked_add(1))
        .ok_or_else(|| ControlError::Invalid("audit storage order is exhausted".into()))?;
    let now = transaction.now;
    let (transaction, _) = query(transaction,
        "INSERT INTO {prefix}security_audit (event_id, occurred_at, actor, action, granting_role, request_id, ip_address, scope_json, before_json, after_json, storage_id) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        vec![Parameter::Id(event_id), Parameter::Time(now), Parameter::Text(context.actor.clone()),
            Parameter::Text(action.into()), Parameter::Text(context.granting_role.clone()), Parameter::Id(context.request_id),
            Parameter::OptionalText(context.ip_address.map(|value| value.to_string())),
            Parameter::Json(scope), Parameter::Json(before), Parameter::Json(after), Parameter::Integer(storage_id)]).await?;
    Ok(transaction)
}
