//! Plans and republishes whose location stopped reporting fail with their stalled result, and plans no one is waiting for are cancelled.

use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::stalled_result;
use crate::platform::_helpers::plans::plan_errors::finish_work_with_errors;
use crate::platform::main::work::_cancel_unread_plans::cancel_unread_plans;
use crate::platform::models::LocationWorkRecord;
use crate::platform::models::LocationWorkResult;
use dagnet_server::platform::main::work::stalled_rows::stalled_rows;
use dagnet_server::platform::models::StalledRow;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Finish one page of stalled work, of one location target or every one, with its stalled result, and cancel one page of plans no one is waiting for; the larger count, so a caller pages until both are done.
pub(crate) async fn fail_stalled_work(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, usize), ControlError> {
    let (transaction, rows) =
        stalled_rows::<StalledRow<LocationWorkRecord>>(transaction, scope).await?;
    let failed: usize = rows.len();
    let results: Vec<(Uuid, LocationWorkResult)> = rows
        .into_iter()
        .map(|row| (row.request_id, stalled_result(&row.work)))
        .collect();
    let transaction = finish_work_with_errors(transaction, results).await?;
    let (transaction, cancelled) = cancel_unread_plans(transaction, scope).await?;
    Ok((transaction, failed.max(cancelled)))
}
