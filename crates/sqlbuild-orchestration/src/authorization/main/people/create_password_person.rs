//! An administrator adds a person who signs in with a password, optionally with a built-in role.

use dagnet_auth::access::models::PermissionScope;
use dagnet_auth::access::types::AccessAction;
use uuid::Uuid;

use dagnet_auth::access::main::administrators::assign_role_in::assign_role_in;
use dagnet_auth::access::main::decisions::authorized::authorized;
use dagnet_auth::access::main::decisions::holds_all::holds_all;
use dagnet_auth::access::main::decisions::required_scopes::required_scopes;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::{RoleAssignmentRequest, RoleKey};
use dagnet_auth::credentials::main::identities::insert_principal::insert_principal;
use dagnet_auth::credentials::main::sessions::hash_new_password::hash_new_password;
use dagnet_auth::credentials::main::sessions::store_password::store_password;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter};

/// Creates `name` with `password` and `role` everywhere in one change; needs `user.manage`, and `role.assign` for a role.
pub async fn create_password_person<A: AccessAction>(
    store: &ControlStore,
    (context, actor): (&AuditContext, Uuid),
    (name, password, role): (&str, &str, Option<BuiltinRole>),
) -> Result<Uuid, ControlError> {
    let scopes: Vec<PermissionScope<A>> = required_scopes(role);
    if !holds_all(store, actor, &scopes).await? {
        let (transaction, _) = authorized(store, (context, actor), &scopes).await?;
        commit(transaction).await?;
    }
    let hash = hash_new_password(password).await?;
    let (transaction, authorized) = authorized(store, (context, actor), &scopes).await?;
    let (transaction, taken) = query(
        transaction,
        "SELECT principal_id FROM sqb_principals WHERE name=$1",
        vec![Parameter::Text(name.into())],
    )
    .await?;
    if !taken.is_empty() {
        return Err(ControlError::Invalid(format!(
            "a person named {name} already exists"
        )));
    }
    let (transaction, principal_id) =
        insert_principal(transaction, &authorized, (Uuid::now_v7(), name)).await?;
    let transaction = store_password(
        transaction,
        &authorized,
        (principal_id, hash),
        serde_json::Value::Null,
    )
    .await?;
    match role {
        Some(role) => {
            let request = RoleAssignmentRequest {
                principal_id,
                role: RoleKey::Builtin(role),
                location_id: None,
                target: None,
                revoke: false,
            };
            assign_role_in(transaction, &authorized, &request).await?;
        }
        None => commit(transaction).await?,
    }
    Ok(principal_id)
}
