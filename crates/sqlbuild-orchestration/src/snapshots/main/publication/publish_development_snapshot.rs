//! Publication keeps development safety defaults inside the snapshot transaction; a published snapshot is decoded for its first reader in the background.

use crate::snapshots::main::publication::_publish_snapshot::publish_snapshot_with_defaults;
use crate::snapshots::main::publication::_warm_snapshot_nodes::warm_snapshot_nodes;
use crate::snapshots::models::SnapshotInput;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub(crate) async fn publish_development_snapshot(
    store: &ControlStore,
    input: &SnapshotInput,
) -> Result<SnapshotRecord, ControlError> {
    let record = publish_snapshot_with_defaults(store, input, true).await?;
    warm_snapshot_nodes(store, record.snapshot_id);
    Ok(record)
}

use dagnet_server::platform::models::SnapshotRecord;
