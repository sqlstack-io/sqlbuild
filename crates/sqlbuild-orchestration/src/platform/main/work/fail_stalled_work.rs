//! Plans and republishes whose location stopped reporting fail with their stalled result, and plans no one is waiting for are cancelled.

use chrono::{DateTime, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::{
    STORED_WORK_SELECT, StalledRow, stall_parameters, stall_window, stalled_result,
    stalled_work_sql,
};
use crate::platform::constants::STALLED_WORK_PAGE;
use crate::platform::main::work::_cancel_unread_plans::cancel_unread_plans;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Finish one page of stalled work, of one location target or every one, with its stalled result, and cancel one page of plans no one is waiting for; the larger count, so a caller pages until both are done.
pub(crate) async fn fail_stalled_work(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, usize), ControlError> {
    let now: DateTime<Utc> = transaction.now;
    let (transaction, window) = stall_window(transaction).await?;
    let mut parameters: Vec<Parameter> = stall_parameters(&window);
    let scoped: &str = if let Some((location_id, target)) = scope {
        parameters.push(Parameter::Id(location_id));
        parameters.push(Parameter::Text(target.to_owned()));
        " AND w.location_id=$5 AND w.target=$6"
    } else {
        ""
    };
    parameters.push(Parameter::Integer(STALLED_WORK_PAGE));
    let limit: usize = parameters.len();
    let (mut transaction, rows) = query_records::<StalledRow>(
        transaction,
        &format!(
            "{STORED_WORK_SELECT}, w.request_id, 1 AS stalled FROM sqb_location_work w \
             WHERE {}{scoped} ORDER BY w.expires_at, w.request_id LIMIT ${limit}",
            stalled_work_sql(1, &window)
        ),
        parameters,
    )
    .await?;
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
