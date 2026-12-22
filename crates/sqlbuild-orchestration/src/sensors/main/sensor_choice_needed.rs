//! Whether turning a paused sensor on needs a choice of catching up or skipping: it has missed events and no `on_resume`.

use crate::sensors::_helpers::ticks::resume::paused_backlog;
use crate::sensors::models::{EventScope, PausedBacklog, SensorCursor, SensorDefinition};
use dagnet_server::scheduler::models::SensorChoiceNeeded;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The sensor and its backlog when it has missed events and no `on_resume`; reads only.
pub(crate) async fn sensor_choice_needed(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (name, definition, cursor): (&str, &SensorDefinition, &SensorCursor),
) -> Result<(ControlTransaction, Option<SensorChoiceNeeded>), ControlError> {
    if definition.on_resume.is_some() {
        return Ok((transaction, None));
    }
    let (transaction, backlog) = paused_backlog(transaction, scope, (definition, cursor)).await?;
    let needed = (backlog != PausedBacklog::default()).then(|| SensorChoiceNeeded {
        trigger_id: scope.trigger_id,
        name: name.to_owned(),
        events: backlog.events,
        more: backlog.more,
    });
    Ok((transaction, needed))
}
