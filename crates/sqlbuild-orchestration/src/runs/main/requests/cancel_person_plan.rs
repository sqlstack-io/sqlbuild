//! A person cancels their unfinished plan: a waiting plan never runs, and a running one stops at its next step.

use uuid::Uuid;

use crate::platform::main::work::cancel_plans::cancel_plans;
use crate::runs::_helpers::requests::plan::own_unfinished_plan;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

/// Finish the requester's unfinished plan `request_id` as cancelled, freeing its place in the queue. Nothing happens for a finished plan or anyone else's.
pub async fn cancel_person_plan(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    plan: (Uuid, &str, Uuid),
) -> Result<(), ControlError> {
    write(store, |transaction| async move {
        let (transaction, own) = own_unfinished_plan(transaction, credentials, plan).await?;
        let transaction = cancel_plans(
            transaction,
            &own.into_iter().collect::<Vec<_>>(),
            "Cancelled",
        )
        .await?;
        Ok((transaction, ()))
    })
    .await
}
