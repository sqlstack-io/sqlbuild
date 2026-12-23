//! Apply the operator's projection and return the before/after audit images in the same transaction.

use serde_json::{Value, json};

use crate::declarations::models::{EditableTriggerState, TriggerDeclaration};
use crate::sensors::main::skip_sensor_event::skip_sensor_event;
use crate::sensors::models::SensorDefinition;
use dagnet_server::changes::models::Change;
use dagnet_server::declarations::main::trigger_timing::trigger_timing;
use dagnet_server::scheduler::models::TriggerStatus;
use dagnet_server::scheduler::models::{TriggerChange, TriggerChangeRequest};
use dagnet_server::sensors::main::read_sensor_cursor::read_sensor_cursor;
use dagnet_server::sensors::main::reset_sensor_cursor::reset_sensor_cursor;
use dagnet_server::sensors::main::resume_sensor::resume_sensor;
use dagnet_server::sensors::models::{EventScope, SensorCursor};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn apply_operator_change(
    transaction: ControlTransaction,
    mut state: EditableTriggerState,
    request: &TriggerChangeRequest,
) -> Result<(ControlTransaction, (Value, Value)), ControlError> {
    let (mut transaction, cursor) = match &state.definition_json {
        TriggerDeclaration::Sensor(_) => {
            if matches!(request.change, TriggerChange::SetCursor { .. }) {
                return Err(ControlError::Invalid(
                    "sensor cursors use storage order; use reset-cursor to replay retained events"
                        .into(),
                ));
            }
            let (transaction, cursor) = read_sensor_cursor(transaction, request.trigger_id).await?;
            (transaction, Some(cursor))
        }
        TriggerDeclaration::Schedule(_) => {
            if matches!(request.change, TriggerChange::SkipEvent { .. }) {
                return Err(ControlError::Invalid(
                    "skip-event is for sensors; a schedule has no events".into(),
                ));
            }
            if request.change.resume().is_some() {
                return Err(ControlError::Invalid(
                    "--catch-up and --skip are for sensors; a schedule runs its latest missed time once when it's turned on".into(),
                ));
            }
            (transaction, None)
        }
    };
    let turned_on = sensor_turned_on(&state, &request.change).is_some();
    let mut before =
        json!({"status_override": state.status_override, "last_tick_for": state.last_tick_for});
    if let Some(cursor) = &cursor {
        before["cursor"] = json!(cursor);
    }
    match request.change {
        TriggerChange::Enable { .. } => state.status_override = Some(TriggerStatus::Running),
        TriggerChange::Pause => state.status_override = Some(TriggerStatus::Paused),
        TriggerChange::ResetDefault { .. } => state.status_override = None,
        TriggerChange::SetCursor { time } => state.last_tick_for = Some(time),
        TriggerChange::ResetCursor => state.last_tick_for = None,
        TriggerChange::SkipEvent { .. } => {}
    }
    let mut moved: Option<SensorCursor> = None;
    let mut resumed: Option<Value> = None;
    let (status, next) = match &state.definition_json {
        TriggerDeclaration::Schedule(definition) => trigger_timing(
            definition,
            state.started_at,
            state.last_tick_for,
            state.status_override,
        )?,
        TriggerDeclaration::Sensor(definition) => {
            match &request.change {
                TriggerChange::ResetCursor => {
                    transaction = reset_sensor_cursor(transaction, request.trigger_id).await?;
                    moved = Some(SensorCursor::default());
                }
                TriggerChange::SkipEvent { event } => {
                    let paused = state.status_override.unwrap_or(definition.default_status)
                        == TriggerStatus::Paused;
                    let after;
                    (transaction, after) =
                        skip_sensor_event(transaction, request, (event, paused)).await?;
                    moved = Some(after);
                }
                _ => {}
            }
            let status = state.status_override.unwrap_or(definition.default_status);
            if turned_on && let Some(cursor) = &cursor {
                let scope = EventScope {
                    trigger_id: request.trigger_id,
                    location_id: state.location_id,
                    target: &state.target,
                    snapshot_id: state.snapshot_id,
                    origin: None,
                };
                let (record, skipped);
                (transaction, (record, skipped)) = resume_sensor(
                    transaction,
                    scope,
                    (&state.name, definition, cursor),
                    request.change.resume(),
                )
                .await?;
                resumed = Some(record);
                moved = skipped.or(moved);
            }
            (
                status,
                (status == TriggerStatus::Running).then_some(transaction.now),
            )
        }
    };
    let mut after = json!({"status_override": state.status_override, "last_tick_for": state.last_tick_for, "reason": request.reason});
    if let Some(cursor) = cursor {
        after["cursor"] = json!(moved.unwrap_or(cursor));
    }
    if let Some(resumed) = resumed {
        after["resume"] = resumed;
    }
    let (mut transaction, _) = query(transaction,
        "UPDATE sqb_trigger_state SET status=$1, status_override=$2, last_tick_for=$3, next_due_at=$4 WHERE trigger_id=$5 \
         AND (status IS DISTINCT FROM $1 OR status_override IS DISTINCT FROM $2 OR last_tick_for IS DISTINCT FROM $3 \
         OR next_due_at IS DISTINCT FROM $4) RETURNING trigger_id",
        vec![Parameter::Text(status.as_str().into()), Parameter::OptionalText(state.status_override.map(|value| value.as_str().into())), Parameter::OptionalTime(state.last_tick_for),
            Parameter::OptionalTime(next), Parameter::Id(request.trigger_id)]).await?;
    transaction
        .changes
        .insert(Change::Trigger(request.trigger_id));
    Ok((transaction, (before, after)))
}

/// The sensor's definition when `change` turns it from paused to running; `None` for a schedule or any other change.
pub(crate) fn sensor_turned_on<'a>(
    state: &'a EditableTriggerState,
    change: &TriggerChange,
) -> Option<&'a SensorDefinition> {
    let TriggerDeclaration::Sensor(definition) = &state.definition_json else {
        return None;
    };
    let after = match change {
        TriggerChange::Enable { .. } => TriggerStatus::Running,
        TriggerChange::ResetDefault { .. } => definition.default_status,
        _ => return None,
    };
    let before = state.status_override.unwrap_or(definition.default_status);
    (before == TriggerStatus::Paused && after == TriggerStatus::Running).then_some(definition)
}
