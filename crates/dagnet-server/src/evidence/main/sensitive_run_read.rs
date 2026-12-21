use crate::api::models::DefaultRole;
use crate::evidence::_helpers::audit_repeats::{audit_due, record_audit};
use crate::evidence::main::begin_run_recall::begin_run_recall;
use crate::evidence::models::RunRecallScope;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::ControlTransaction;
use serde_json::{Value, json};
use std::time::Duration;
use uuid::Uuid;
/// A sensitive run read, authorized for `action` each time and audited as `audit_action` in the same transaction, once per `repeat` window when given.
pub async fn sensitive_run_read<T, A>(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, default_role, action): ((Uuid, &str, Uuid), DefaultRole, A),
    ((audit_action, read, details), repeat): (
        (
            &str,
            impl AsyncFnOnce(
                ControlTransaction,
                &RunRecallScope,
            ) -> Result<(ControlTransaction, T), ControlError>,
            impl FnOnce(&T) -> Value,
        ),
        Option<Duration>,
    ),
) -> Result<Option<T>, ControlError>
where
    A: dagnet_auth::access::types::AccessAction + Send + Sync,
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let Some((transaction, scope, Some((context, permission)))) =
        begin_run_recall(store, credentials, run, (default_role, Some(action))).await?
    else {
        return Ok(None);
    };
    let (transaction, result) = read(transaction, &scope).await?;
    let key = (context.actor.as_str(), audit_action, run.2);
    let audited: bool = repeat.is_none_or(|window| audit_due(key, window));
    let transaction = if audited {
        append_audit(
            transaction,
            &context,
            (Uuid::now_v7(), audit_action),
            (
                json!(permission),
                json!(null),
                json!({"run_id": run.2, "read": details(&result)}),
            ),
        )
        .await?
    } else {
        transaction
    };
    commit(transaction).await?;
    if audited && repeat.is_some() {
        record_audit(key);
    }
    Ok(Some(result))
}
