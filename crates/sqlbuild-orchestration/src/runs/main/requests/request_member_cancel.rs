//! A person cancels one member job inside its group run while the member is still queued or running.

use uuid::Uuid;

use crate::run_core::runs::main::requests::cancel_member_in::cancel_member_in;
use crate::run_core::runs::models::CancelMemberRequest;
use dagnet_auth::credentials::models::AuditContext;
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
        cancel_member_in::<crate::runs::models::SqlRunHost>(transaction, credentials, request)
    })
    .await
}
