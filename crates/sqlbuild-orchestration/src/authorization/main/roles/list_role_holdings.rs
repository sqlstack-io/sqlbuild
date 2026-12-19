//! Administrators who assign roles see every assignment and SSO group mapping.

use dagnet_auth::access::models::NoAmbientGrant;
use dagnet_auth::access::models::PermissionScope;
use dagnet_auth::access::types::AccessAction;
use uuid::Uuid;

use crate::authorization::models::RoleHoldings;
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;

/// Assignments by person name, then group mappings by group; requires `role.assign` everywhere.
pub async fn list_role_holdings<A: AccessAction>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
) -> Result<RoleHoldings, ControlError> {
    let (transaction, _) = begin_authorized(
        (store, TransactionMode::Read),
        (context, credentials),
        &PermissionScope::<A>::action(A::ROLE_ASSIGN, None),
        NoAmbientGrant,
    )
    .await?;
    let (transaction, assignments) = query(
        transaction,
        "SELECT a.assignment_id, a.principal_id, p.name, a.role_key, a.location_id, a.target \
         FROM sqb_role_assignments a JOIN sqb_principals p ON p.principal_id=a.principal_id \
         ORDER BY p.name, a.role_key, a.location_id, a.target",
        Vec::new(),
    )
    .await?;
    let (transaction, group_roles) = query(
        transaction,
        "SELECT group_name, role_key, location_id, target FROM sqb_group_roles \
         ORDER BY group_name, role_key, location_id, target",
        Vec::new(),
    )
    .await?;
    commit(transaction).await?;
    Ok(RoleHoldings {
        assignments: assignments
            .into_iter()
            .map(decode_row)
            .collect::<Result<_, _>>()?,
        group_roles: group_roles
            .into_iter()
            .map(decode_row)
            .collect::<Result<_, _>>()?,
    })
}
