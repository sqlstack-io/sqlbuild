//! A relaunched worker's credential is the run's only live one, so a worker of an earlier launch can't report for it.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::credentials::_helpers::tokens::{issue, revoke};
use crate::credentials::models::{AuditContext, CredentialScope, IssuedToken};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Revoke every live credential of run `run_id` and issue its claim `claim_id` a new one, in one audited transaction; the caller authorizes token management.
pub async fn reissue_run_token(
    store: &ControlStore,
    context: &AuditContext,
    (run_id, claim_id): (Uuid, Uuid),
    expires_at: DateTime<Utc>,
) -> Result<IssuedToken, ControlError> {
    let mut transaction = begin(store, TransactionMode::Write).await?;
    let live;
    (transaction, live) = query(
        transaction,
        "SELECT token_id FROM {prefix}access_tokens WHERE run_id=$1 AND revoked_at IS NULL ORDER BY token_id",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    for row in live {
        let token_id: Uuid = serde_json::from_value(row["token_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        (transaction, _) = revoke(transaction, context, token_id).await?;
    }
    let (transaction, issued) = issue(
        transaction,
        context,
        CredentialScope::Run { run_id, claim_id },
        expires_at,
    )
    .await?;
    commit(transaction).await?;
    Ok(issued)
}
