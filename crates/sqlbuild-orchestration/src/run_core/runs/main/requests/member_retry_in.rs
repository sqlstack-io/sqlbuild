//! `member_retry_in`: the member's next attempt, attempt N+1, which its dependents wait for, and the next attempts of the other members its failure blocked; it takes the place of a queued automatic retry and leaves the `[retry]` policy's count alone.

use crate::run_core::runs::_helpers::requests::member_retry::retry_member;
use crate::run_core::runs::models::RetryMemberRequest;
use crate::run_core::runs::types::RunHost;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, ControlTransaction};
use uuid::Uuid;

/// The member's next attempt, attempt N+1, which its dependents wait for, and the next attempts of the other members its failure blocked; it takes the place of a queued automatic retry and leaves the `[retry]` policy's count alone. Whether it was new.
pub(crate) async fn member_retry_in<H: RunHost>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    request: &RetryMemberRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    retry_member::<H>(store, (context, credentials), request).await
}
