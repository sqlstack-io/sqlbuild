//! Administrators who assign roles see what each role usable on a target grants and how many hold it.

use uuid::Uuid;

use crate::authorization::_helpers::role_overview::{read_role_facts, role_overviews};
use crate::authorization::models::{Action, RoleOverview};
use crate::authorization::types::PermissionScope;
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;

/// Built-in roles first, then custom roles by key; requires `role.assign` everywhere.
pub async fn list_role_definitions(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
) -> Result<Vec<RoleOverview>, ControlError> {
    let (transaction, _) = begin_authorized(
        (store, TransactionMode::Read),
        (context, credentials),
        &PermissionScope::action(Action::RoleAssign, None),
        DefaultRole::None,
    )
    .await?;
    let (transaction, facts) = read_role_facts(transaction, (location_id, target)).await?;
    commit(transaction).await?;
    role_overviews(facts)
}
