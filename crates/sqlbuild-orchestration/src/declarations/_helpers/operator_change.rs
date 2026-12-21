//! Apply an operator change and its audit record in one transaction, with retry-safe request identity.

use std::collections::BTreeSet;

use serde_json::json;
use uuid::Uuid;

use crate::declarations::_helpers::operator_state::{apply_operator_change, sensor_turned_on};
use crate::declarations::models::EditableTriggerState;
use crate::sensors::main::read_sensor_cursor::read_sensor_cursor;
use crate::sensors::main::sensor_choice_needed::sensor_choice_needed;
use crate::sensors::models::EventScope;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::scheduler::models::SensorChoiceNeeded;
use dagnet_server::scheduler::models::{TriggerChange, TriggerChangeRequest};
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

/// The sensor `request` would turn on with missed events and no choice of what to do with them; none for a retry of a change already recorded, which applies nothing. Changes nothing.
pub(crate) async fn choice_needed(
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

/// Refuse a batch with a change other than enable, pause or reset_default, or two changes to one trigger.
pub(crate) fn check_batch(requests: &[TriggerChangeRequest]) -> Result<(), ControlError> {
    if requests.iter().any(|request| {
        !matches!(
            request.change,
            TriggerChange::Enable { .. }
                | TriggerChange::Pause
                | TriggerChange::ResetDefault { .. }
        )
    }) {
        return Err(ControlError::Invalid(
            "only enable, pause and reset_default change several triggers at once".into(),
        ));
    }
    let mut triggers: BTreeSet<Uuid> = BTreeSet::new();
    if !requests
        .iter()
        .all(|request| triggers.insert(request.trigger_id))
    {
        return Err(ControlError::Invalid(
            "a batch changes each trigger at most once".into(),
        ));
    }
    Ok(())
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
