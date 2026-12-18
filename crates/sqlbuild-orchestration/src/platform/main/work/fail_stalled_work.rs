//! Plans and republishes whose location stopped reporting fail with their stalled result, and plans no one is waiting for are cancelled.

use chrono::{DateTime, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::{stalled_result, stalled_rows};
use crate::platform::main::work::_cancel_unread_plans::cancel_unread_plans;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Finish one page of stalled work, of one location target or every one, with its stalled result, and cancel one page of plans no one is waiting for; the larger count, so a caller pages until both are done.
pub(crate) async fn fail_stalled_work(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, usize), ControlError> {
    let now: DateTime<Utc> = transaction.now;
    let (mut transaction, rows) = stalled_rows(transaction, scope).await?;
    let failed: usize = rows.len();
    for row in rows {
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_location_work SET result_json=$2, completed_at=$3 \
             WHERE request_id=$1 AND completed_at IS NULL",
            vec![
                Parameter::Id(row.request_id),
                Parameter::Json(json!(stalled_result(&row.work))),
                Parameter::Time(now),
            ],
        )
        .await?;
    }
    let (transaction, cancelled) = cancel_unread_plans(transaction, scope).await?;
    Ok((transaction, failed.max(cancelled)))
}
