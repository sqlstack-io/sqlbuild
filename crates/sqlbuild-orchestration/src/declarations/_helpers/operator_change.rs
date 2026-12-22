//! Apply an operator change and its audit record in one transaction, with retry-safe request identity.

use serde_json::json;
use uuid::Uuid;

use crate::declarations::_helpers::operator_state::{apply_operator_change, sensor_turned_on};
use crate::declarations::models::EditableTriggerState;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::scheduler::models::SensorChoiceNeeded;
use dagnet_server::scheduler::models::TriggerChangeRequest;
use dagnet_server::sensors::main::read_sensor_cursor::read_sensor_cursor;
use dagnet_server::sensors::main::sensor_choice_needed::sensor_choice_needed;
use dagnet_server::sensors::models::EventScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn change_trigger_in(
    transaction: ControlTransaction,
    context: &AuditContext,
    request: &TriggerChangeRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    if request.actor.trim().is_empty() || request.actor != context.actor {
        return Err(ControlError::Invalid(
            "trigger changes require the authenticated audit actor".into(),
        ));
    }
    let body =
        serde_json::to_value(request).map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, previous) = query(
        transaction,
        "SELECT scope_json FROM sqb_security_audit WHERE event_id=$1 AND action='trigger.changed'",
        vec![Parameter::Id(request.event_id)],
    )
    .await?;
    if let Some(previous) = previous.first() {
        if previous["scope_json"].get("request") != Some(&body) {
            return Err(ControlError::Invalid(
                "trigger change event ID already has different content".into(),
            ));
        }
        return Ok((transaction, false));
    }
    let (transaction, state) = editable_state(transaction, request.trigger_id).await?;
    let snapshot_id = state.snapshot_id;
    let (transaction, (before, after)) = apply_operator_change(transaction, state, request).await?;
    let transaction = append_audit(
        transaction,
        context,
        (request.event_id, "trigger.changed"),
        (
            json!({"trigger_id": request.trigger_id, "snapshot_id": snapshot_id, "request": body}),
            before,
            after,
        ),
    )
    .await?;
    Ok((transaction, true))
}

/// The trigger's current definition and operator state.
async fn editable_state(
    transaction: ControlTransaction,
    trigger_id: Uuid,
) -> Result<(ControlTransaction, EditableTriggerState), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT t.definition_json, t.name, t.location_id, t.target, t.snapshot_id, s.started_at, s.last_tick_for, s.status_override \
         FROM sqb_triggers t JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
         WHERE t.trigger_id=$1 AND t.removed_in_snapshot_id IS NULL",
        vec![Parameter::Id(trigger_id)],
    )
    .await?;
    let state = decode_row(rows.into_iter().next().ok_or_else(|| {
        ControlError::Invalid("trigger does not exist in the current snapshot".into())
    })?)?;
    Ok((transaction, state))
}
impl dagnet_server::scheduler::types::TriggerOperator for crate::authorization::models::Action {
    async fn authorize(
        transaction: ControlTransaction,
        who: (&AuditContext, Uuid),
        request: &TriggerChangeRequest,
    ) -> Result<(ControlTransaction, (AuditContext, TriggerChangeRequest)), ControlError> {
        crate::declarations::_helpers::trigger_scope::authorize_trigger_change(
            transaction,
            who,
            request,
        )
        .await
    }
    async fn apply(
        transaction: ControlTransaction,
        context: &AuditContext,
        request: &TriggerChangeRequest,
    ) -> Result<(ControlTransaction, bool), ControlError> {
        change_trigger_in(transaction, context, request).await
    }
    /// Retried changes need no choice because their effects are already recorded.
    async fn choice_needed(
        transaction: ControlTransaction,
        request: &TriggerChangeRequest,
    ) -> Result<(ControlTransaction, Option<SensorChoiceNeeded>), ControlError> {
        if request.change.resume().is_some() {
            return Ok((transaction, None));
        }
        let (transaction, recorded) = query(
        transaction,
        "SELECT 1 AS recorded FROM sqb_security_audit WHERE event_id=$1 AND action='trigger.changed'",
        vec![Parameter::Id(request.event_id)],
    )
    .await?;
        if !recorded.is_empty() {
            return Ok((transaction, None));
        }
        let (transaction, state) = editable_state(transaction, request.trigger_id).await?;
        let Some(definition) = sensor_turned_on(&state, &request.change) else {
            return Ok((transaction, None));
        };
        let (transaction, cursor) = read_sensor_cursor(transaction, request.trigger_id).await?;
        let scope = EventScope {
            trigger_id: request.trigger_id,
            location_id: state.location_id,
            target: &state.target,
            snapshot_id: state.snapshot_id,
            origin: None,
        };
        sensor_choice_needed(transaction, scope, (&state.name, definition, &cursor)).await
    }
}
