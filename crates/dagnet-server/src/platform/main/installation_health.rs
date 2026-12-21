//! Read the current scheduler lease while holding the transaction used to report its loss.
use crate::platform::models::InstallationHealth;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub async fn installation_health(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, InstallationHealth), ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query(transaction,
        "SELECT i.installation_id, l.expires_at AS lease_expires_at, CASE WHEN l.expires_at>$1 THEN 1 ELSE 0 END AS leader \
         FROM {prefix}installation i LEFT JOIN {prefix}scheduler_lease l ON l.name='scheduler' WHERE i.singleton=1",
        vec![Parameter::Time(now)]).await?;
    let health: InstallationHealth = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("control store has no installation".into()))?,
    )?;
    Ok((transaction, health))
}
