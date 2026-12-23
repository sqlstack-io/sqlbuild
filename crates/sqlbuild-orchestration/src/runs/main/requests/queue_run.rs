//! Publish request facts, queued facts and initial node projections in the caller's transaction.

use crate::run_core::runs::main::lifecycle::queue_members::queue_members;
use crate::run_core::runs::models::RunKind;
use crate::runs::_helpers::requests::job::frozen_group_children;
use crate::runs::models::RunRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// `request`, and a group's members after it, queued together in statements that do not grow with the number of members.
pub(crate) async fn queue_run(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, children) = if request.kind == RunKind::JobGroup {
        frozen_group_children(transaction, request).await?
    } else {
        (transaction, Vec::new())
    };
    let requests: Vec<&RunRequest> = std::iter::once(request).chain(&children).collect();
    queue_members::<crate::runs::models::SqlRunHost>(transaction, requests).await
}
