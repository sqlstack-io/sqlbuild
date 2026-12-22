//! Whether turning a paused sensor on needs a choice of catching up or skipping: it has missed events and no `on_resume`.

use crate::scheduler::models::SensorChoiceNeeded;
use crate::sensors::models::{EventScope, PausedBacklog, SensorCursor};
use crate::sensors::types::Sensor;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The sensor and its backlog when it has missed events and no `on_resume`; reads only.
pub async fn sensor_choice_needed<D: Sensor>(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (name, definition, cursor): (&str, &D, &SensorCursor),
) -> Result<(ControlTransaction, Option<SensorChoiceNeeded>), ControlError> {
    if definition.on_resume().is_some() {
        return Ok((transaction, None));
    }
    let (transaction, backlog) = definition.backlog(transaction, scope, cursor).await?;
    let needed = (backlog != PausedBacklog::default()).then(|| SensorChoiceNeeded {
        trigger_id: scope.trigger_id,
        name: name.to_owned(),
        events: backlog.events,
        more: backlog.more,
    });
    Ok((transaction, needed))
}
