//! A run's Recall events, a page at a time, read in the caller's transaction.

use dagnet_server::evidence::models::RunRecallScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

use crate::runs::models::RunEventRecord;
use crate::warehouse_history::_helpers::run_recall;
use crate::warehouse_history::types::RunEventPage;

/// The page of `scope`'s events after `page`'s storage ID, of its types or every type.
pub(crate) async fn run_events_in(
    transaction: ControlTransaction,
    scope: &RunRecallScope,
    page: RunEventPage<'_>,
) -> Result<(ControlTransaction, Vec<RunEventRecord>), ControlError> {
    run_recall::run_events_in(transaction, scope, page).await
}
