//! A trigger override needs its permission on every node of the trigger's scope; turning a sensor on with a skip also needs reset_cursor there.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::authorization::main::decisions::deny_authorization::deny;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::declarations::_helpers::operator_change::change_trigger_in;
use crate::declarations::_helpers::trigger_scope::trigger_scope;
use crate::declarations::models::{TriggerChange, TriggerChangeRequest};
use crate::sensors::models::SensorResume;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

pub async fn change_person_trigger(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    request: &TriggerChangeRequest,
) -> Result<bool, ControlError> {
    let (transaction, scope) = trigger_scope(
        begin(store, TransactionMode::Write).await?,
        (context, credentials),
        request,
    )
    .await?;
    let (transaction, authorized) = authorize_person(
        transaction,
        (context, credentials),
        &scope,
        DefaultRole::None,
    )
    .await?;
    let (transaction, context) = if request.change
        == (TriggerChange::Enable {
            resume: Some(SensorResume::Skip),
        }) {
        let skip = PermissionScope {
            action: Action::SensorResetCursor,
            ..scope
        };
        authorize_person(
            transaction,
            (context, credentials),
            &skip,
            DefaultRole::None,
        )
        .await?
    } else {
        (transaction, authorized)
    };
    if request.reason.trim().is_empty() {
        return deny(
            transaction,
            &context,
            json!({"trigger_id":request.trigger_id}),
            "trigger override requires a reason",
        )
        .await;
    }
    let request = TriggerChangeRequest {
        actor: context.actor.clone(),
        ..request.clone()
    };
    let (transaction, applied) = change_trigger_in(transaction, &context, &request).await?;
    commit(transaction).await?;
    Ok(applied)
}
