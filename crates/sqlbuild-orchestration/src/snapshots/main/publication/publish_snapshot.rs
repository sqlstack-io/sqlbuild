//! Publish a generation using ordinary production trigger defaults.

use crate::snapshots::main::publication::_publish_snapshot::publish_snapshot_with_defaults;
use crate::snapshots::main::publication::_warm_snapshot_nodes::warm_snapshot_nodes;
use crate::snapshots::models::{SnapshotInput, SnapshotRecord};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Reject stale generations without changing the last good snapshot; a published one is decoded for its first reader in the background.
pub async fn publish_snapshot(
    store: &ControlStore,
    input: &SnapshotInput,
) -> Result<SnapshotRecord, ControlError> {
    let record = publish_snapshot_with_defaults(store, input, false).await?;
    warm_snapshot_nodes(store, record.snapshot_id);
    Ok(record)
}
