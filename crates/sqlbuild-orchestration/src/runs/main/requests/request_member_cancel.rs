//! A person cancels one member job inside its group run while the member is still queued or running.

use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::runs::_helpers::requests::cancel::cancel_member_in;
use crate::runs::models::CancelMemberRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

/// Whether the cancel was new; replaying the same request returns false.
pub async fn request_member_cancel(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    request: &CancelMemberRequest,
) -> Result<bool, ControlError> {
    write(store, |transaction| {
        cancel_member_in(transaction, credentials, request)
    })
    .await
}
