//! Authenticated installation administrators assign additive built-ins; code never assigns people.

use serde_json::json;

use crate::access::_helpers::write_scoped_role::write_scoped_role;
use crate::access::main::administrators::apply_change::apply_change;
use crate::access::main::decisions::deny_authorization::deny;
use crate::access::models::{AdministratorChange, BuiltinRole, RoleAssignmentRequest, RoleKey};
use crate::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub async fn assign_role_in(
    transaction: ControlTransaction,
    context: &AuditContext,
    request: &RoleAssignmentRequest,
) -> Result<bool, ControlError> {
    if request
        .target
        .as_ref()
        .is_some_and(|target| target.trim().is_empty())
        || (request.target.is_some() && request.location_id.is_none())
    {
        return Err(ControlError::Invalid(
            "role target requires a location and a nonempty name".into(),
        ));
    }
    if let RoleKey::Custom(key) = &request.role
        && (key.trim().is_empty() || request.location_id.is_none())
    {
        return Err(ControlError::Invalid(
            "custom role assignment requires a location and a nonempty role key".into(),
        ));
    }
    if request.role == RoleKey::Builtin(BuiltinRole::Admin) {
        if request.location_id.is_some() || request.target.is_some() {
            return deny(
                transaction,
                context,
                json!(request),
                "administrator assignment must be installation-wide",
            )
            .await;
        }
        return apply_change(
            transaction,
            context,
            (
                request.principal_id,
                if request.revoke {
                    AdministratorChange::Revoke
                } else {
                    AdministratorChange::Grant
                },
            ),
        )
        .await;
    }
    let transaction = if let RoleKey::Custom(key) = &request.role
        && !request.revoke
    {
        let (transaction, published) = query(transaction,
            "SELECT role_key FROM {prefix}effective_roles WHERE location_id=$1 AND role_key=$2 AND ($3 IS NULL OR target=$3) LIMIT 1",
            vec![Parameter::OptionalId(request.location_id), Parameter::Text(key.clone()), Parameter::OptionalText(request.target.clone())]).await?;
        if published.is_empty() {
            return Err(ControlError::Invalid(format!(
                "role {key} is neither a built-in role nor a custom role this location has published"
            )));
        }
        transaction
    } else {
        transaction
    };
    let (transaction, people) = query(
        transaction,
        "SELECT principal_id,disabled_at FROM {prefix}principals WHERE principal_id=$1",
        vec![Parameter::Id(request.principal_id)],
    )
    .await?;
    if people
        .first()
        .is_none_or(|person| !request.revoke && !person["disabled_at"].is_null())
    {
        return deny(
            transaction,
            context,
            json!(request),
            "role assignment requires an enabled person; revocation requires an existing person",
        )
        .await;
    }
    let (transaction, applied) = write_scoped_role(transaction, context, request).await?;
    commit(transaction).await?;
    Ok(applied)
}
