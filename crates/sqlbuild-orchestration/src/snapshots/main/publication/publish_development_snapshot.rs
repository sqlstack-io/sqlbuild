//! Publication keeps development safety defaults inside the snapshot transaction; a published snapshot is decoded for its first reader in the background.

use crate::snapshots::main::publication::publish_snapshot_with_defaults::publish_snapshot_with_defaults;
use crate::snapshots::models::SnapshotInput;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub(crate) async fn publish_development_snapshot(
    store: &ControlStore,
    input: &SnapshotInput,
) -> Result<SnapshotRecord, ControlError> {
    publish_snapshot_with_defaults(store, input, true, None).await
}

use dagnet_server::platform::models::SnapshotRecord;
