//! Installation administrator membership; callers establish bootstrap or authenticated authority.

use serde_json::json;
use uuid::Uuid;

use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{AuditContext, CredentialChange};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub async fn grant_installation_admin(
    transaction: ControlTransaction,
    context: &AuditContext,
    principal_id: Uuid,
    source: &str,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, people) = query(
        transaction,
        "SELECT principal_id FROM {prefix}principals WHERE principal_id=$1 AND disabled_at IS NULL",
        vec![Parameter::Id(principal_id)],
    )
    .await?;
    if people.is_empty() {
        return Err(ControlError::Invalid(
            "administrator must be an active person".into(),
        ));
    }
    let assignment_id = Uuid::now_v7();
    let (mut transaction, rows) = query(
        transaction,
        "INSERT INTO {prefix}role_assignments (assignment_id,principal_id,role_key,active_key) \
         VALUES ($1,$2,'admin',$3) ON CONFLICT (active_key) DO NOTHING RETURNING assignment_id",
        vec![
            Parameter::Id(assignment_id),
            Parameter::Id(principal_id),
            Parameter::Text(format!("{principal_id}:admin:installation")),
        ],
    )
    .await?;
    let applied = !rows.is_empty();
    if applied {
        transaction = append_audit(
            transaction,
            context,
            (assignment_id, "role.assigned"),
            (
                json!({"principal_id": principal_id}),
                json!(null),
                json!({"role_key":"admin", "source":source, "assignment_id":assignment_id}),
            ),
        )
        .await?;
        transaction.changes.insert(CredentialChange::Credentials);
    }
    Ok((transaction, applied))
}
