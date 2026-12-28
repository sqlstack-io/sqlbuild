//! Publish a generation using ordinary production trigger defaults.

use crate::snapshots::main::publication::publish_snapshot_with_defaults::publish_snapshot_with_defaults;
use crate::snapshots::models::SnapshotInput;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Reject stale generations without changing the last good snapshot; a published one is decoded for its first reader in the background.
pub async fn publish_snapshot(
    store: &ControlStore,
    input: &SnapshotInput,
) -> Result<SnapshotRecord, ControlError> {
    publish_snapshot_with_defaults(store, input, false, None).await
}

use dagnet_server::platform::models::SnapshotRecord;
