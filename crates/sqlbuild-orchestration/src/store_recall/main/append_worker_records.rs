//! Store the active worker's batch of Recall rows.

use sqlbuild_recall::records::models::{RecallRow, RowEnvelope};

use crate::store_recall::_helpers::recall_rows::append_worker_records as append_rows;
use crate::store_recall::models::RecallAppendOutcome;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// One outcome per row, in delivery order.
pub(crate) async fn append_worker_records(
    transaction: ControlTransaction,
    envelope: &RowEnvelope,
    rows: &[RecallRow],
) -> Result<(ControlTransaction, Vec<RecallAppendOutcome>), ControlError> {
    append_rows(transaction, envelope, rows).await
}
