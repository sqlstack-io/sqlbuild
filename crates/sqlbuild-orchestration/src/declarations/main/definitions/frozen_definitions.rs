//! Runs resolve immutable snapshot documents, never a later deployment's job projections; an unreadable snapshot leaves the caller's transaction usable.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::declarations::constants::DEFINITION_DOCUMENTS;
use crate::declarations::models::{Definitions, FrozenDefinitions};
use dagnet_server::snapshots::main::read_snapshots_documents::read_snapshots_documents;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The declarations of each snapshot, read 100 snapshots per statement; one that no longer decodes is `ControlError::UnreadableSnapshot` when taken, so the caller can still fail only its own unit in the same transaction.
pub(crate) async fn frozen_definitions(
    transaction: ControlTransaction,
    snapshot_ids: impl IntoIterator<Item = Uuid>,
) -> Result<(ControlTransaction, FrozenDefinitions), ControlError> {
    let snapshot_ids: BTreeSet<Uuid> = snapshot_ids.into_iter().collect();
    let (transaction, mut documents) =
        read_snapshots_documents(transaction, &snapshot_ids, Some(&DEFINITION_DOCUMENTS)).await?;
    let mut frozen = FrozenDefinitions::default();
    for snapshot_id in snapshot_ids {
        let decoded = Definitions::frozen(
            snapshot_id,
            &documents.remove(&snapshot_id).unwrap_or_default(),
        );
        frozen.by_snapshot.insert(snapshot_id, decoded);
    }
    Ok((transaction, frozen))
}
