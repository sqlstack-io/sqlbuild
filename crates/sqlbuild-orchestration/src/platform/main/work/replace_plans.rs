//! A person's newer plan on a target replaces their unfinished ones there.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::platform::_helpers::plans::plan_errors::plan_error_result;
use crate::platform::constants::PLAN_REPLACED_CODE;
use crate::platform::models::StoredLocationWork;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Finish each plan with the replaced error naming the newer plan's `command` and `job`, so a location that has not taken it never does and a late result from one that has is refused.
pub(crate) async fn replace_plans(
    transaction: ControlTransaction,
    plans: &[&StoredLocationWork],
    replaced_by: Value,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    let mut transaction = transaction;
    for stored in plans {
        let result = plan_error_result(
            stored.session_id.unwrap_or_else(Uuid::nil),
            json!({"code": PLAN_REPLACED_CODE, "message": "Replaced by a newer plan",
                "replaced_by": replaced_by}),
        );
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_location_work SET result_json=$2, completed_at=$3 \
             WHERE request_id=$1 AND completed_at IS NULL",
            vec![
                Parameter::Id(stored.record.request_json.request_id),
                Parameter::Json(json!(result)),
                Parameter::Time(now),
            ],
        )
        .await?;
    }
    Ok(transaction)
}
