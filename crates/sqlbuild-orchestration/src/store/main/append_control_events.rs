//! Sequence many new facts of one invocation in a fixed number of statements, however many there are.

use crate::store::_helpers::control_events::{event_row, next_sequence};
use crate::store::_helpers::recall_rows::write_events;
use crate::store::errors::ControlError;
use crate::store::models::{ControlEvent, ControlTransaction};

/// Each event's storage ID, in the order given. Every event belongs to `invocation_id` and is new: one the store already holds is an error, since a retried fact is appended one at a time with its conflict evidence.
pub(crate) async fn append_control_events(
    transaction: ControlTransaction,
    (invocation_id, events): (&str, Vec<ControlEvent<'_>>),
) -> Result<(ControlTransaction, Vec<i64>), ControlError> {
    if events.is_empty() {
        return Ok((transaction, Vec::new()));
    }
    let (transaction, first, started_at) = next_sequence(transaction, invocation_id).await?;
    let mut event_ids: Vec<String> = Vec::with_capacity(events.len());
    let mut rows = Vec::with_capacity(events.len());
    for (sequence, event) in (first..).zip(events) {
        if event.invocation_id != invocation_id {
            return Err(ControlError::Invalid(
                "batched events belong to one invocation".into(),
            ));
        }
        event_ids.push(event.event_id.to_string());
        rows.push(event_row(event, (sequence, started_at.as_deref()))?);
    }
    let (transaction, stored) = write_events(transaction, &rows).await?;
    let storage_ids: Vec<i64> = event_ids
        .iter()
        .map(|event_id| {
            stored.get(event_id).copied().ok_or_else(|| {
                ControlError::Invalid("run event conflicts with a durable fact".into())
            })
        })
        .collect::<Result<_, _>>()?;
    Ok((transaction, storage_ids))
}
