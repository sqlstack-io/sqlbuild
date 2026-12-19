//! Administrators who assign roles see every assignment and SSO group mapping.

use crate::access::models::NoAmbientGrant;
use crate::access::models::PermissionScope;
use crate::access::types::AccessAction;
use uuid::Uuid;

use crate::access::main::decisions::begin_authorized::begin_authorized;
use crate::access::models::RoleHoldings;
use crate::credentials::models::AuditContext;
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
         FROM {prefix}role_assignments a JOIN {prefix}principals p ON p.principal_id=a.principal_id \
         ORDER BY p.name, a.role_key, a.location_id, a.target",
        Vec::new(),
    )
    .await?;
    let (transaction, group_roles) = query(
        transaction,
        "SELECT group_name, role_key, location_id, target FROM {prefix}group_roles \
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
