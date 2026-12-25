//! SQL condition matching for paused sensors.
use crate::sensors::_helpers::events::conditions::pending_events;
use crate::sensors::constants::BACKLOG_COUNT_LIMIT;
use crate::sensors::models::SensorDefinition;
use dagnet_server::sensors::models::{EventScope, PausedBacklog, SensorCursor};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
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
