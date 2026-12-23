//! A person retries a failed or cancelled member job inside its group run while the group run is still going.

use uuid::Uuid;

use crate::run_core::runs::_helpers::requests::member_retry::member_retry_in;
use crate::run_core::runs::models::RetryMemberRequest;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;

/// Whether the retry was new; replaying the same request returns false.
pub async fn request_member_retry(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    request: &RetryMemberRequest,
) -> Result<bool, ControlError> {
    let (transaction, created) =
        member_retry_in::<crate::runs::models::SqlRunHost>(store, credentials, request).await?;
    commit(transaction).await?;
    Ok(created)
}
