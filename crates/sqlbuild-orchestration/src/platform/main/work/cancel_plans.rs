//! Plans no one wants any more end as cancelled.

use serde_json::json;
use uuid::Uuid;

use crate::platform::_helpers::plans::plan_errors::finish_plans_with_error;
use crate::platform::constants::PLAN_CANCELLED_CODE;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Finish each plan, given with its location session, with the cancelled error saying `message`, so a location that has not taken it never does and one planning it stops at its next step.
pub(crate) async fn cancel_plans(
    transaction: ControlTransaction,
    plans: &[(Uuid, Option<Uuid>)],
    message: &str,
) -> Result<ControlTransaction, ControlError> {
    finish_plans_with_error(
        transaction,
        plans,
        &json!({"code": PLAN_CANCELLED_CODE, "message": message}),
    )
    .await
}
