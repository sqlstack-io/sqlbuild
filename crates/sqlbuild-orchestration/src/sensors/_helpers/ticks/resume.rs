//! A paused sensor's backlog, when an operator paused it, and the skip that starts it from now.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authorization::main::decisions::holds_target_in::holds_target_in;
use crate::authorization::models::Action;
use crate::sensors::_helpers::events::conditions::pending_events;
use crate::sensors::_helpers::events::sources::deliver_current_source_events;
use crate::sensors::_helpers::ticks::attempts::last_attempt;
use crate::sensors::_helpers::ticks::facts::{append_evaluation, commit_cursor};
use crate::sensors::constants::BACKLOG_COUNT_LIMIT;
use crate::sensors::main::sensor_failing::sensor_failing;
use crate::sensors::models::{
    AbandonReason, EventScope, PausedBacklog, PausedSensor, SensorCondition, SensorCursor,
    SensorDefinition, SensorEvaluationOutcome, SensorFailing, StoredSensor,
};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::scheduler::models::SensorResume;
use dagnet_server::scheduler::models::TriggerStatus;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// None preserves the stored cursor; a deployment that skips backlog must also retire its outstanding request, even for a polling sensor.
pub(crate) fn deployment_skip(
    sensor: &SensorDefinition,
    old: Option<&Row>,
    newest: i64,
) -> Result<Option<Value>, ControlError> {
    if let Some(row) = old {
        let starts_listening = sensor.when.is_some()
            && row["definition_json"]
                .get("when")
                .is_none_or(Value::is_null);
        let turns_on = row["status_override"].is_null()
            && row["status"].as_str() == Some(TriggerStatus::Paused.as_str())
            && sensor.default_status == TriggerStatus::Running;
        if !starts_listening
            && !(turns_on && sensor.on_resume.unwrap_or(SensorResume::Skip) == SensorResume::Skip)
        {
            return Ok(None);
        }
    }
    let mut cursor: SensorCursor = old
        .map(|row| &row["cursor_json"])
        .filter(|value| !value.is_null())
        .map(|value| serde_json::from_value(value.clone()))
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))?
        .unwrap_or_default();
    if sensor.when.is_none() {
        return Ok(Some(Value::Null));
    }
    cursor.event_storage_id = cursor.event_storage_id.max(newest);
    Ok(Some(json!(cursor)))
}

/// The events after `cursor` the sensor hasn't handled; none for a polling sensor.
pub(crate) async fn paused_backlog(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (definition, cursor): (&SensorDefinition, &SensorCursor),
) -> Result<(ControlTransaction, PausedBacklog), ControlError> {
    let Some(condition) = &definition.when else {
        return Ok((transaction, PausedBacklog::default()));
    };
    let (transaction, (events, more)) =
        pending_events(transaction, scope, (condition, cursor, BACKLOG_COUNT_LIMIT)).await?;
    Ok((transaction, PausedBacklog { events, more }))
}

/// Move the cursor past every event there is now, and record each selected source's current event handled, so the sensor is only called with events that arrive later; the cursor it moved to. A polling sensor has no events to skip and keeps its cursor.
pub(crate) async fn skip_to_now(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (definition, cursor): (&SensorDefinition, &SensorCursor),
) -> Result<(ControlTransaction, SensorCursor), ControlError> {
    if definition.when.is_none() {
        return Ok((transaction, cursor.clone()));
    }
    let (mut transaction, rows) = query(
        transaction,
        "SELECT COALESCE(MAX(storage_id),0) AS newest FROM recall_events",
        Vec::new(),
    )
    .await?;
    let newest: i64 = rows
        .first()
        .and_then(|row| row["newest"].as_i64())
        .unwrap_or_default();
    if let Some(
        condition @ (SensorCondition::SourceNewData { .. } | SensorCondition::SourceStale { .. }),
    ) = &definition.when
    {
        transaction =
            deliver_current_source_events(transaction, scope, &[(scope.trigger_id, condition)])
                .await?;
    }
    let after = SensorCursor {
        event_storage_id: newest.max(cursor.event_storage_id),
        ..cursor.clone()
    };
    let transaction = commit_cursor(transaction, scope.trigger_id, &after).await?;
    Ok((transaction, after))
}

/// Record the sensor's tick still out as abandoned, so its answer can't queue runs.
pub(crate) async fn abandon_in_flight(
    transaction: ControlTransaction,
    trigger_id: Uuid,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, last) = last_attempt(transaction, trigger_id).await?;
    match last {
        Some(Ok((fact, None))) => {
            append_evaluation(
                transaction,
                &fact.request,
                SensorEvaluationOutcome::Abandoned {
                    reason: AbandonReason::Skipped,
                },
            )
            .await
        }
        _ => Ok(transaction),
    }
}

/// What a person sees of a paused sensor: its backlog, when an operator paused it, and its `on_resume`; `None` while it runs.
pub(crate) async fn paused_sensor(
    transaction: ControlTransaction,
    (scope, reader): (EventScope<'_>, (Uuid, DefaultRole)),
    sensor: &StoredSensor,
) -> Result<(ControlTransaction, Option<PausedSensor>), ControlError> {
    if sensor.status != Some(TriggerStatus::Paused) {
        return Ok((transaction, None));
    }
    let cursor = sensor.cursor_json.clone().unwrap_or_default();
    let (transaction, backlog) =
        paused_backlog(transaction, scope, (&sensor.definition_json, &cursor)).await?;
    let (transaction, paused_at) = paused_at(transaction, scope.trigger_id).await?;
    let (transaction, can_skip) = skip_allowed(transaction, scope, reader).await?;
    let paused = PausedSensor {
        backlog,
        paused_at,
        on_resume: sensor.definition_json.on_resume,
        can_skip,
    };
    Ok((transaction, Some(paused)))
}

/// Whether the reader may turn the sensor on skipping what it missed: trigger.toggle and sensor.reset_cursor on every node of its target.
async fn skip_allowed(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (principal_id, default_role): (Uuid, DefaultRole),
) -> Result<(ControlTransaction, bool), ControlError> {
    let mut transaction = transaction;
    for action in [Action::TriggerToggle, Action::SensorResetCursor] {
        let held;
        (transaction, held) = holds_target_in(
            transaction,
            principal_id,
            (action, scope.location_id, scope.target),
            default_role,
        )
        .await?;
        if !held {
            return Ok((transaction, false));
        }
    }
    Ok((transaction, true))
}

/// Whether the sensor is failing, and while it's paused, what turning it on would catch up on or skip.
pub(crate) async fn sensor_condition(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    (trigger_id, sensor): (Uuid, &StoredSensor),
    reader: (Uuid, DefaultRole),
) -> Result<
    (
        ControlTransaction,
        (Option<SensorFailing>, Option<PausedSensor>),
    ),
    ControlError,
> {
    let (transaction, failing) = sensor_failing(transaction, trigger_id).await?;
    let scope = EventScope {
        trigger_id,
        location_id,
        target,
        snapshot_id: sensor.snapshot_id,
        origin: None,
    };
    let (transaction, paused) = paused_sensor(transaction, (scope, reader), sensor).await?;
    Ok((transaction, (failing, paused)))
}

/// When an operator paused the sensor, if their pause is its newest on, off or reset change; `None` when its code pauses it.
pub(crate) async fn paused_at(
    transaction: ControlTransaction,
    trigger_id: Uuid,
) -> Result<(ControlTransaction, Option<DateTime<Utc>>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT occurred_at, scope_json -> 'request' -> 'change' ->> 'kind' AS kind FROM sqb_security_audit \
         WHERE action='trigger.changed' AND scope_json ->> 'trigger_id'=$1 \
         AND scope_json -> 'request' -> 'change' ->> 'kind' IN ('enable','pause','reset_default') \
         ORDER BY occurred_at DESC, event_id DESC LIMIT 1",
        vec![Parameter::Text(trigger_id.to_string())],
    )
    .await?;
    let paused = rows
        .into_iter()
        .find(|row| row["kind"].as_str() == Some("pause"))
        .map(|row| serde_json::from_value(row["occurred_at"].clone()))
        .transpose()
        .map_err(|error| ControlError::Schema(format!("trigger change time: {error}")))?;
    Ok((transaction, paused))
}
