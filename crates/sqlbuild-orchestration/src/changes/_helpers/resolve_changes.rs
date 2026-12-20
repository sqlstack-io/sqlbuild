//! SQLBuild's resolution of a transaction's changes, which every store SQLBuild opens carries.

use std::collections::BTreeSet;

use crate::changes::_helpers::resolution::{change_messages, sqlite_changes};
use crate::changes::models::SqliteDelivery;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{
    ChangeKey, ControlStore, ControlTransaction, ResolvedChanges, TransactionMode,
};
use dagnet_store::store::types::Resolution;

/// The messages `keys` send: as PostgreSQL notification payloads, or delivered on the SQLite file's in-process channel once the commit succeeds.
pub(crate) fn resolve_changes(
    transaction: ControlTransaction,
    keys: BTreeSet<ChangeKey>,
) -> Resolution {
    Box::pin(resolve(transaction, keys))
}

async fn resolve(
    transaction: ControlTransaction,
    keys: BTreeSet<ChangeKey>,
) -> Result<(ControlTransaction, ResolvedChanges), ControlError> {
    let (transaction, messages) = change_messages(transaction, keys).await?;
    let resolved = match &transaction.store {
        ControlStore::Postgres(_) => ResolvedChanges {
            notices: messages
                .iter()
                .map(serde_json::to_string)
                .collect::<Result<_, _>>()
                .map_err(|error| ControlError::Invalid(error.to_string()))?,
            after_commit: None,
        },
        ControlStore::Sqlite(_) if transaction.mode == TransactionMode::Read => {
            ResolvedChanges::default()
        }
        ControlStore::Sqlite(sqlite) => {
            let sender = sqlite_changes(&sqlite.path)?;
            ResolvedChanges {
                notices: Vec::new(),
                after_commit: Some(Box::new(SqliteDelivery { sender, messages })),
            }
        }
    };
    Ok((transaction, resolved))
}
