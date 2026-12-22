//! Turning a paused sensor on applies the operator's choice, else its `on_resume`, to the events from while it was paused, inside the change's own transaction.

use serde_json::{Value, json};

use crate::scheduler::models::SensorResume;
use crate::sensors::_helpers::resume::{abandon_in_flight, skip_to_now};
use crate::sensors::main::paused_at::paused_at;
use crate::sensors::models::{EventScope, PausedBacklog, SensorCursor};
use crate::sensors::types::Sensor;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Catch up on or skip the sensor's backlog, refusing when it has one and neither `choice` nor its `on_resume` says which; what it did, for the change's audit record, and the cursor a skip moved to.
pub async fn resume_sensor<D: Sensor>(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (name, definition, cursor): (&str, &D, &SensorCursor),
    choice: Option<SensorResume>,
) -> Result<(ControlTransaction, (Value, Option<SensorCursor>)), ControlError> {
    let (transaction, backlog) = definition.backlog(transaction, scope, cursor).await?;
    if backlog == PausedBacklog::default() {
        return Ok((transaction, (json!({"backlog": backlog}), None)));
    }
    let Some(resume) = choice.or(definition.on_resume()) else {
        let (_, since) = paused_at(transaction, scope.trigger_id).await?;
        return Err(ControlError::Invalid(refusal(name, backlog, since)));
    };
    let record = json!({"backlog": backlog, "resume": resume});
    match resume {
        SensorResume::CatchUp => Ok((transaction, (record, None))),
        SensorResume::Skip => {
            let transaction = abandon_in_flight::<D>(transaction, scope.trigger_id).await?;
            let (transaction, after) =
                skip_to_now(transaction, scope, (definition, cursor)).await?;
            Ok((transaction, (record, Some(after))))
        }
    }
}

/// Why the sensor can't be turned on without a choice: how many events wait, and since when.
fn refusal(
    name: &str,
    backlog: PausedBacklog,
    since: Option<chrono::DateTime<chrono::Utc>>,
) -> String {
    let count = match (backlog.more, backlog.events) {
        (false, events) => events.to_string(),
        (true, 0) => "an uncounted number of".to_owned(),
        (true, events) => format!("at least {events}"),
    };
    let noun = if backlog.events == 1 && !backlog.more {
        "event"
    } else {
        "events"
    };
    let paused = since.map_or_else(String::new, |since| {
        format!(" (paused at {})", since.to_rfc3339())
    });
    format!(
        "sensor {name} has {count} {noun} from while it was paused{paused}; choose to catch up on them, in order, or skip them and start from now: \
         turn it on with --catch-up or --skip (resume \"catch_up\" or \"skip\" through the API), or set on_resume on the sensor"
    )
}
