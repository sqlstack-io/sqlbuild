//! A person's newer plan on a target replaces their unfinished ones there.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::platform::_helpers::plans::plan_errors::finish_plans_with_error;
use crate::platform::constants::PLAN_REPLACED_CODE;
use crate::platform::models::StoredLocationWork;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Finish each plan with the replaced error naming the newer plan's `command` and `job`, so a location that has not taken it never does and a late result from one that has is refused.
pub(crate) async fn replace_plans(
    transaction: ControlTransaction,
    plans: &[&StoredLocationWork],
    replaced_by: Value,
) -> Result<ControlTransaction, ControlError> {
    let plans: Vec<(Uuid, Option<Uuid>)> = plans
        .iter()
        .map(|stored| (stored.record.request_json.request_id, stored.session_id))
        .collect();
    finish_plans_with_error(
        transaction,
        &plans,
        &json!({"code": PLAN_REPLACED_CODE, "message": "Replaced by a newer plan",
            "replaced_by": replaced_by}),
    )
    .await
}
