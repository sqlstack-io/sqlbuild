//! A snapshot's every node, decoded once and shared, so concurrent readers never hold more than one copy.

use uuid::Uuid;

use crate::snapshots::_helpers::whole_snapshot::{SNAPSHOT_NODES, cached_nodes};
use crate::snapshots::types::SnapshotNodes;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Every node of the snapshot; the first reader decodes it within the shared memory budget while the others wait.
pub(crate) async fn snapshot_nodes(
    store: &ControlStore,
    snapshot_id: Uuid,
) -> Result<SnapshotNodes, ControlError> {
    cached_nodes(&SNAPSHOT_NODES, store, snapshot_id).await
}
