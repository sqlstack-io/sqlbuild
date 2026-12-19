//! Writes and audits one assignment or revocation of a role that isn't admin.

use serde_json::json;
use uuid::Uuid;

use crate::access::models::RoleAssignmentRequest;
use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{AuditContext, CredentialChange};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Writes and audits one assignment or revocation of a role that isn't admin, leaving the commit to the caller.
pub(crate) async fn write_scoped_role(
    transaction: ControlTransaction,
    context: &AuditContext,
    request: &RoleAssignmentRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let role = serde_json::to_value(&request.role)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let key = serde_json::to_string(&(
        request.principal_id,
        &request.role,
        request.location_id,
        &request.target,
    ))
    .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let assignment_id = Uuid::now_v7();
    let (mut transaction, changed) = if request.revoke {
        query(
            transaction,
            "DELETE FROM {prefix}role_assignments WHERE active_key=$1 RETURNING assignment_id",
            vec![Parameter::Text(key)],
        )
        .await?
    } else {
        query(transaction, "INSERT INTO {prefix}role_assignments (assignment_id,principal_id,role_key,location_id,target,active_key) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (active_key) DO NOTHING RETURNING assignment_id",
            vec![Parameter::Id(assignment_id),Parameter::Id(request.principal_id),Parameter::Text(role.as_str().unwrap_or_default().into()),Parameter::OptionalId(request.location_id),Parameter::OptionalText(request.target.clone()),Parameter::Text(key)]).await?
    };
    let applied = !changed.is_empty();
    if applied {
        transaction = append_audit(
            transaction,
            context,
            (
                assignment_id,
                if request.revoke {
                    "role.revoked"
                } else {
                    "role.assigned"
                },
            ),
            (json!(request), json!(null), json!({"assignments":changed})),
        )
        .await?;
        transaction.changes.insert(CredentialChange::Credentials);
    }
    Ok((transaction, applied))
}
