//! Append new facts of any number of invocations in statements that do not grow with their number.

use crate::store_recall::_helpers::recall_rows::append_invocations_events;
use crate::store_recall::models::RecallAppendOutcome;
use dagnet_server::events::models::ControlEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each event's outcome, in order, as `append_control_event` would give it.
pub(crate) async fn append_control_events_of_runs(
    transaction: ControlTransaction,
    events: Vec<ControlEvent<'_>>,
) -> Result<(ControlTransaction, Vec<RecallAppendOutcome>), ControlError> {
    append_invocations_events(transaction, events).await
}
