//! Sequence scheduler and platform facts inside the caller's serialized transaction.

use crate::store::_helpers::control_events::{event_row, next_sequence};
use crate::store::errors::ControlError;
use crate::store::main::append_recall::append_recall;
use crate::store::models::{ControlEvent, ControlTransaction, RecallAppendOutcome};

pub(crate) async fn append_control_event(
    transaction: ControlTransaction,
    event: ControlEvent<'_>,
) -> Result<(ControlTransaction, RecallAppendOutcome), ControlError> {
    let (transaction, sequence, started_at) =
        next_sequence(transaction, &event.invocation_id).await?;
    let row = event_row(event, (sequence, started_at.as_deref()))?;
    append_recall(transaction, &row).await
}
