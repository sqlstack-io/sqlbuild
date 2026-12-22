//! A person sees a trigger's on/off history only with view on every current node; an unknown trigger is refused alike.

use crate::scheduler::models::TriggerChangeRequest;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

use crate::access::main::row_in_target::row_in_target;
use crate::access::models::TargetRow;
use crate::api::models::DefaultRole;
use crate::scheduler::models::PersonTriggerChange;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;

/// `None` when the trigger is not in this location and target; authorization runs first either way.
pub async fn list_person_trigger_changes<
    A: dagnet_auth::access::types::AccessAction + Send + Sync,
>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    ((location_id, target), (trigger_id, limit)): ((Uuid, &str), (Uuid, u32)),
    (default_role, redact_text): (DefaultRole, crate::api::types::RedactText),
) -> Result<Option<Vec<PersonTriggerChange>>, ControlError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let Some(transaction) = row_in_target::<A>(
        store,
        (context, credentials),
        ((location_id, target), TargetRow::Trigger(trigger_id)),
        default_role,
    )
    .await?
    else {
        return Ok(None);
    };
    let (transaction, changes) =
        trigger_changes_in(transaction, trigger_id, limit, redact_text).await?;
    commit(transaction).await?;
    Ok(Some(changes))
}
/// A trigger's operator changes from the security audit, newest first, with a person actor's name.
async fn trigger_changes_in(
    transaction: ControlTransaction,
    trigger_id: Uuid,
    limit: u32,
    redact_text: crate::api::types::RedactText,
) -> Result<(ControlTransaction, Vec<PersonTriggerChange>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT a.scope_json, a.occurred_at, p.name AS actor_name FROM {prefix}security_audit a \
         LEFT JOIN {prefix}principals p ON 'principal:' || CAST(p.principal_id AS TEXT)=a.actor \
         WHERE a.action='trigger.changed' AND a.scope_json ->> 'trigger_id'=$1 \
         ORDER BY a.occurred_at DESC, a.event_id DESC LIMIT $2",
        vec![
            Parameter::Text(trigger_id.to_string()),
            Parameter::Integer(i64::from(limit.min(1000))),
        ],
    )
    .await?;
    let changes = rows
        .into_iter()
        .map(|row| {
            let request: TriggerChangeRequest =
                serde_json::from_value(row["scope_json"]["request"].clone())
                    .map_err(|error| ControlError::Schema(format!("trigger change: {error}")))?;
            let snapshot_id = serde_json::from_value(row["scope_json"]["snapshot_id"].clone())
                .map_err(|error| ControlError::Schema(format!("trigger change: {error}")))?;
            let occurred_at = serde_json::from_value(row["occurred_at"].clone())
                .map_err(|error| ControlError::Schema(format!("trigger change: {error}")))?;
            Ok(PersonTriggerChange {
                event_id: request.event_id,
                change: request.change,
                actor: request.actor,
                actor_name: row["actor_name"].as_str().map(str::to_owned),
                reason: redact_text(&request.reason),
                occurred_at,
                snapshot_id,
            })
        })
        .collect::<Result<_, ControlError>>()?;
    Ok((transaction, changes))
}
