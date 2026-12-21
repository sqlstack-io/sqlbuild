//! A plan no one is waiting for is cancelled, to spare the location and the warehouse the work.

use uuid::Uuid;

use crate::platform::main::work::cancel_plans::cancel_plans;
use dagnet_server::platform::main::work::unread_plans::unread_plans;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Cancel one page of unfinished plans, of one location target or every one, that no one has read for `PLAN_UNREAD_SECONDS`, counting from the request when never read, or whose requester left their page `PLAN_LEFT_SECONDS` ago without reading them since; how many were cancelled.
pub(in crate::platform) async fn cancel_unread_plans(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, usize), ControlError> {
    let (transaction, plans) = unread_plans(transaction, scope).await?;
    let transaction = cancel_plans(
        transaction,
        &plans,
        "Cancelled: no one was waiting for this plan",
    )
    .await?;
    Ok((transaction, plans.len()))
}
