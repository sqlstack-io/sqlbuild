//! Publish a new pinned execution and its operator audit atomically, including retry identity.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::run_core::runs::main::lifecycle::replace_queued_retries::replace_queued_retries;
use crate::runs::_helpers::requests::permissions::authorize_execution;
use crate::runs::_helpers::requests::publication::publish_request;
use crate::runs::_helpers::requests::rerun::frozen_rerun;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::models::RerunRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// No credentials means a trusted direct-store owner, never an HTTP-supplied role.
pub(crate) async fn request_rerun_in(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    request: &RerunRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    dagnet_server::runs::main::history::request_rerun::request_rerun(
        transaction,
        (context, credentials),
        request,
        (
            async |transaction, identity, frozen| {
                authorize_execution(transaction, identity, (frozen, Action::RunRerun)).await
            },
            frozen_rerun,
            async |transaction, frozen| {
                let (transaction, _) = publish_request(transaction, frozen).await?;
                replace_queued_retries::<crate::runs::models::SqlRunHost>(transaction, frozen).await
            },
        ),
    )
    .await
}
