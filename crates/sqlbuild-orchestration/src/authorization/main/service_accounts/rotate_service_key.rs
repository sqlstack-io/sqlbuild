//! Rotation issues a new key; the replaced key works on for the overlap, and at most one old key is kept.

use chrono::Duration;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::_helpers::service_accounts::{
    audit_change, begin_account_change, finish_change,
};
use crate::authorization::constants::SERVICE_KEY_PREFIX;
use crate::authorization::models::Action;
use crate::authorization::models::{IssuedServiceKey, ServiceAccountAuthority, ServiceKeyRotation};
use dagnet_auth::credentials::constants::MAX_KEY_OVERLAP_MINUTES;
use dagnet_auth::credentials::main::service_keys::issue_service_key::issue_service_key;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter};
use dagnet_store::store::types::Row;

/// Issues `principal_id` a new key, keeping the replaced one for the overlap; a person needs `user.manage`.
pub async fn rotate_service_key(
    store: &ControlStore,
    (context, authority): (&AuditContext, ServiceAccountAuthority),
    (principal_id, rotation): (Uuid, ServiceKeyRotation),
) -> Result<IssuedServiceKey, ControlError> {
    let overlap = rotation.overlap_minutes.unwrap_or(0);
    if !(0..=MAX_KEY_OVERLAP_MINUTES).contains(&overlap) {
        return Err(ControlError::Invalid(format!(
            "the overlap is 0 to {MAX_KEY_OVERLAP_MINUTES} minutes"
        )));
    }
    let (transaction, authorized) =
        begin_account_change::<Action>(store, (context, authority), principal_id).await?;
    let now = transaction.now;
    let (transaction, replaced) = query(transaction,
        "UPDATE sqb_service_account_keys SET revoked_at=$1 WHERE principal_id=$2 AND revoked_at IS NULL \
         AND expires_at IS NOT NULL AND expires_at>$1 RETURNING prefix",
        vec![Parameter::Time(now), Parameter::Id(principal_id)]).await?;
    let ends = (overlap > 0).then(|| now + Duration::minutes(overlap));
    let (transaction, current) = match ends {
        Some(ends) => query(transaction,
            "UPDATE sqb_service_account_keys SET expires_at=$1 WHERE principal_id=$2 AND revoked_at IS NULL \
             AND expires_at IS NULL RETURNING prefix",
            vec![Parameter::Time(ends), Parameter::Id(principal_id)]).await?,
        None => query(transaction,
            "UPDATE sqb_service_account_keys SET revoked_at=$1 WHERE principal_id=$2 AND revoked_at IS NULL \
             AND expires_at IS NULL RETURNING prefix",
            vec![Parameter::Time(now), Parameter::Id(principal_id)]).await?,
    };
    let (transaction, issued) = issue_service_key(
        transaction,
        &authorized,
        (principal_id, None, SERVICE_KEY_PREFIX),
    )
    .await?;
    let transaction = audit_change(
        transaction,
        &authorized,
        (principal_id, "service_account.key_rotated"),
        (
            json!({"key_prefixes": prefixes(&current), "stopped_old_key_prefixes": prefixes(&replaced)}),
            json!({"key_prefix": issued.prefix, "old_key_expires_at": ends}),
        ),
    )
    .await?;
    Ok(IssuedServiceKey {
        account: finish_change(transaction, principal_id).await?,
        key: issued.key,
    })
}

/// The prefixes of the keys an update returned.
fn prefixes(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .filter_map(|row| row["prefix"].as_str().map(str::to_owned))
        .collect()
}
