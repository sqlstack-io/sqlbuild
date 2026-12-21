//! SQL condition matching and reader permissions for paused sensors.
use crate::authorization::main::decisions::holds_target_in::holds_target_in;
use crate::authorization::models::Action;
use crate::sensors::_helpers::events::conditions::pending_events;
use crate::sensors::constants::BACKLOG_COUNT_LIMIT;
use crate::sensors::main::sensor_failing::sensor_failing;
use crate::sensors::models::{PausedSensor, SensorDefinition, SensorFailing, StoredSensor};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::scheduler::models::TriggerStatus;
use dagnet_server::sensors::main::paused_at::paused_at;
use dagnet_server::sensors::models::{EventScope, PausedBacklog, SensorCursor};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;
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
