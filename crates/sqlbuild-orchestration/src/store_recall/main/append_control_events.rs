//! Append many new facts of one invocation in a fixed number of statements, however many there are.

use crate::store_recall::_helpers::recall_rows::append_events;
use dagnet_server::events::models::ControlEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each event's storage ID, in the order given. Every event belongs to `invocation_id` and is new: one the store already holds is an error, since a retried fact is appended one at a time with its conflict evidence.
pub(crate) async fn append_control_events(
    transaction: ControlTransaction,
    (invocation_id, events): (&str, Vec<ControlEvent<'_>>),
) -> Result<(ControlTransaction, Vec<i64>), ControlError> {
    append_events(transaction, (invocation_id, events)).await
}
