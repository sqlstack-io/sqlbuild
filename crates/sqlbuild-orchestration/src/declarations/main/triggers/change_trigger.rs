//! Commit an operator fact with its projection and security audit.

use crate::declarations::_helpers::operator_change::change_trigger_in;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::scheduler::models::TriggerChangeRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

/// Authorization belongs to the API boundary; `actor` is authenticated, not client input.
pub async fn change_trigger(
    store: &ControlStore,
    context: &AuditContext,
    request: &TriggerChangeRequest,
) -> Result<bool, ControlError> {
    write(store, |transaction| {
        change_trigger_in(transaction, context, request)
    })
    .await
}
