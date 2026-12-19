//! Replace one live credential without widening its scope or extending its lifetime; the replaced one works on for the overlap.

use chrono::Duration;
use serde_json::json;
use uuid::Uuid;

use crate::credentials::_helpers::tokens::{issue, revoke};
use crate::credentials::constants::MAX_KEY_OVERLAP_MINUTES;
use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{AuditContext, IssuedToken, TokenIdentity};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// The trusted caller authorizes token management; the old UUID is not an authentication proof. A token already replaced, even one still in its overlap, can't be rotated again.
pub async fn rotate_token(
    store: &ControlStore,
    context: &AuditContext,
    (token_id, overlap_minutes): (Uuid, i64),
) -> Result<IssuedToken, ControlError> {
    if !(0..=MAX_KEY_OVERLAP_MINUTES).contains(&overlap_minutes) {
        return Err(ControlError::Invalid(format!(
            "the overlap is 0 to {MAX_KEY_OVERLAP_MINUTES} minutes"
        )));
    }
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = transaction.now;
    let (transaction, rows) = query(
        transaction,
        "SELECT token_id, scope_json AS scope, expires_at FROM {prefix}access_tokens \
         WHERE token_id=$1 AND revoked_at IS NULL AND expires_at>$2",
        vec![Parameter::Id(token_id), Parameter::Time(now)],
    )
    .await?;
    let before: TokenIdentity = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("token is not active".into()))?,
    )?;
    let stops_at = (overlap_minutes > 0)
        .then(|| (now + Duration::minutes(overlap_minutes)).min(before.expires_at));
    let transaction = match stops_at {
        None => revoke(transaction, context, token_id).await?.0,
        Some(stops_at) => query(
            transaction,
            "UPDATE {prefix}access_tokens SET revoked_at=$1 WHERE token_id=$2 AND revoked_at IS NULL",
            vec![Parameter::Time(stops_at), Parameter::Id(token_id)],
        )
        .await?
        .0,
    };
    let (transaction, issued) =
        issue(transaction, context, before.scope, before.expires_at).await?;
    let mut after = json!(issued.identity);
    after["old_token_stops_at"] = json!(stops_at);
    let transaction = append_audit(
        transaction,
        context,
        (
            Uuid::new_v5(&issued.identity.token_id, b"rotated"),
            "token.rotated",
        ),
        (json!(before.scope), json!(before), after),
    )
    .await?;
    commit(transaction).await?;
    Ok(issued)
}
