//! Whether another installation administrator remains, and the denial of a membership change.

use serde_json::json;
use uuid::Uuid;

use crate::access::main::decisions::deny_authorization::deny;
use crate::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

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
