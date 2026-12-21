//! Sequence scheduler and platform facts inside the caller's serialized transaction.

use crate::store_recall::_helpers::recall_rows::{event_row, next_sequence};
use crate::store_recall::main::append_recall::append_recall;
use crate::store_recall::models::RecallAppendOutcome;
use dagnet_server::events::models::ControlEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn append_control_event(
    transaction: ControlTransaction,
    event: ControlEvent<'_>,
) -> Result<(ControlTransaction, RecallAppendOutcome), ControlError> {
    let (transaction, sequence, started_at) =
        next_sequence(transaction, &event.invocation_id).await?;
    let row = event_row(event, (sequence, started_at.as_deref()))?;
    append_recall(transaction, &row).await
}
