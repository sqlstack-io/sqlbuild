//! `cancel_member_in`: a person's cancel of member `job_key` of a group run, authorized on the member's own job: a queued member ends before it launches, a running one stops.

use crate::run_core::runs::_helpers::requests::cancel::cancel_member;
use crate::run_core::runs::models::CancelMemberRequest;
use crate::run_core::runs::types::RunHost;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;

/// A person's cancel of member `job_key` of a group run, authorized on the member's own job: a queued member ends before it launches, a running one stops. A member that already ended is refused; a replay goes to the attempt it cancelled, even once the member was retried. Whether the cancel was new.
pub(crate) async fn cancel_member_in<H: RunHost>(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    request: &CancelMemberRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    cancel_member::<H>(transaction, credentials, request).await
}
