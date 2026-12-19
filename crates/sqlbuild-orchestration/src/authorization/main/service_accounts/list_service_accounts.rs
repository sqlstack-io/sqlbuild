//! Administrators who manage people or give roles see every service account and its working keys.

use crate::authorization::_helpers::service_accounts::{begin_listing, service_account_summaries};
use crate::authorization::models::{ServiceAccountAuthority, ServiceAccountSummary};
use dagnet_auth::access::types::AccessAction;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;

/// Every service account by name; a person needs `user.manage` or `role.assign` everywhere.
pub async fn list_service_accounts<A: AccessAction>(
    store: &ControlStore,
    (context, authority): (&AuditContext, ServiceAccountAuthority),
) -> Result<Vec<ServiceAccountSummary>, ControlError> {
    let transaction = begin_listing::<A>(store, (context, authority)).await?;
    let (transaction, accounts) = service_account_summaries(transaction, None).await?;
    commit(transaction).await?;
    Ok(accounts)
}
