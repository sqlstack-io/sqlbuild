//! A person cancels their unfinished plan: a waiting plan never runs, and a running one stops at its next step.

use serde_json::json;
use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::platform::_helpers::plans::plan_errors::finish_plans_with_error;
use crate::platform::constants::PLAN_CANCELLED_CODE;
use crate::runs::_helpers::requests::plan::own_unfinished_plan;
use crate::store::errors::ControlError;
use crate::store::main::write::write;
use crate::store::models::ControlStore;

/// Finish the requester's unfinished plan `request_id` as cancelled, freeing its place in the queue. Nothing happens for a finished plan or anyone else's.
pub async fn cancel_person_plan(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    plan: (Uuid, &str, Uuid),
) -> Result<(), ControlError> {
    write(store, |transaction| async move {
        let (transaction, own) = own_unfinished_plan(transaction, credentials, plan).await?;
        let transaction = finish_plans_with_error(
            transaction,
            &own.into_iter().collect::<Vec<_>>(),
            &json!({"code": PLAN_CANCELLED_CODE, "message": "Cancelled"}),
        )
        .await?;
        Ok((transaction, ()))
    })
    .await
}
