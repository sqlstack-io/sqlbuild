//! `queue_members`: queue already frozen runs without expanding their membership again.

use crate::run_core::runs::_helpers::lifecycle::events::append_run_events;
use crate::run_core::runs::_helpers::lifecycle::queued::{insert_pending_nodes, project};
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Queue already frozen runs without expanding their membership again.
pub(crate) async fn queue_members<H: RunHost>(
    transaction: ControlTransaction,
    requests: Vec<&H::Request>,
) -> Result<ControlTransaction, ControlError> {
    let transaction = dagnet_server::runs::main::queue::queue_members::queue_members(
        transaction,
        &requests,
        project::<H>,
        append_run_events::<H>,
    )
    .await?;
    let pending: Vec<_> = requests
        .into_iter()
        .map(|request| (request, request.selection()))
        .collect();
    insert_pending_nodes::<H>(transaction, &pending).await
}
