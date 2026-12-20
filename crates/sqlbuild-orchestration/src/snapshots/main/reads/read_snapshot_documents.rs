//! Decode immutable documents within the caller's consistent snapshot transaction.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::main::reads::read_snapshots_documents::read_snapshots_documents;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn read_snapshot_documents(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    kinds: Option<&[&str]>,
) -> Result<(ControlTransaction, BTreeMap<String, Value>), ControlError> {
    let (transaction, mut documents) =
        read_snapshots_documents(transaction, &BTreeSet::from([snapshot_id]), kinds).await?;
    Ok((
        transaction,
        documents.remove(&snapshot_id).unwrap_or_default(),
    ))
}
