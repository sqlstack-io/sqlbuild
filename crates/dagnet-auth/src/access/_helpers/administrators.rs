//! Installation administrator membership: granting it, changing a person's eligibility, whether another administrator remains, and the denial of a change.

use crate::access::main::decisions::deny_authorization::deny;
use crate::access::models::AdministratorChange;
use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{AuditContext, CredentialChange};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
use uuid::Uuid;

/// Another active installation administrator who is a person exists; a lost one is restored with grant-admin.
pub(crate) async fn remaining_administrator(
    transaction: ControlTransaction,
    principal_id: Uuid,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT COUNT(*) AS administrators FROM {prefix}role_assignments a JOIN {prefix}principals p USING(principal_id) \
         WHERE a.role_key='admin' AND a.location_id IS NULL AND a.target IS NULL \
         AND p.disabled_at IS NULL AND p.principal_id<>$1 \
         AND NOT EXISTS (SELECT 1 FROM {prefix}service_accounts s WHERE s.principal_id=p.principal_id)",
        vec![Parameter::Id(principal_id)]).await?;
    Ok((
        transaction,
        rows.first()
            .and_then(|row| row["administrators"].as_i64())
            .is_some_and(|count| count > 0),
    ))
}

pub(crate) async fn deny_change(
    transaction: ControlTransaction,
    context: &AuditContext,
    principal_id: Uuid,
    reason: &str,
) -> Result<bool, ControlError> {
    deny(
        transaction,
        context,
        json!({"principal_id":principal_id}),
        reason,
    )
    .await
}

pub(crate) async fn apply_change(
    transaction: ControlTransaction,
    context: &AuditContext,
    (principal_id, change): (Uuid, AdministratorChange),
) -> Result<bool, ControlError> {
    let (mut transaction, rows) = query(transaction,
        "SELECT p.disabled_at,a.assignment_id FROM {prefix}principals p LEFT JOIN {prefix}role_assignments a \
         ON p.principal_id=a.principal_id AND a.role_key='admin' AND a.location_id IS NULL \
         AND a.target IS NULL WHERE p.principal_id=$1",
        vec![Parameter::Id(principal_id)]).await?;
    let Some(person) = rows.first() else {
        return deny_change(
            transaction,
            context,
            principal_id,
            "target must be a person",
        )
        .await;
    };
    let active = person["disabled_at"].is_null();
    let administrator = !person["assignment_id"].is_null();
    if active
        && administrator
        && matches!(
            change,
            AdministratorChange::Revoke | AdministratorChange::Disable
        )
    {
        let other;
        (transaction, other) = remaining_administrator(transaction, principal_id).await?;
        if !other {
            return deny_change(
                transaction,
                context,
                principal_id,
                "cannot remove or disable the final installation administrator",
            )
            .await;
        }
    }
    let now = transaction.now;

    let changed;
    let action = match change {
        AdministratorChange::Grant => {
            if !active {
                return deny_change(
                    transaction,
                    context,
                    principal_id,
                    "administrator must be an active person",
                )
                .await;
            }
            let applied;
            (transaction, applied) =
                grant_installation_admin(transaction, context, principal_id, "manual").await?;
            commit(transaction).await?;
            return Ok(applied);
        }
        AdministratorChange::Revoke => {
            (transaction, changed) = query(
                transaction,
                "DELETE FROM {prefix}role_assignments WHERE principal_id=$1 AND role_key='admin' \
                 AND location_id IS NULL AND target IS NULL RETURNING assignment_id",
                vec![Parameter::Id(principal_id)],
            )
            .await?;
            "role.revoked"
        }
        AdministratorChange::Disable | AdministratorChange::Enable => {
            let disable = change == AdministratorChange::Disable;
            let predicate = if disable { "IS NULL" } else { "IS NOT NULL" };
            (transaction, changed) = query(transaction,
                &format!("UPDATE {{prefix}}principals SET disabled_at=$1 WHERE principal_id=$2 AND disabled_at {predicate} RETURNING principal_id"),
                vec![Parameter::OptionalTime(disable.then_some(now)),Parameter::Id(principal_id)]).await?;
            if disable {
                "principal.disabled"
            } else {
                "principal.enabled"
            }
        }
    };
    let applied = !changed.is_empty();
    if applied {
        transaction = append_audit(transaction, context, (Uuid::now_v7(), action),
            (json!({"principal_id":principal_id}), json!({"administrator":administrator,"enabled":active}),
             json!({"administrator":administrator && change!=AdministratorChange::Revoke,"enabled":change==AdministratorChange::Enable || (active && change!=AdministratorChange::Disable)}))).await?;
        transaction.changes.insert(CredentialChange::Credentials);
    }
    commit(transaction).await?;
    Ok(applied)
}

pub(crate) async fn grant_installation_admin(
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
