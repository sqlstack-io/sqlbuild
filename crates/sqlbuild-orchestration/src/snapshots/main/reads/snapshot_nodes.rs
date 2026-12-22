//! A snapshot's every node, decoded once and shared, so concurrent readers never hold more than one copy.

use std::sync::PoisonError;

use uuid::Uuid;

use crate::snapshots::_helpers::whole_snapshot::{SNAPSHOT_NODES, cached_nodes};
use crate::snapshots::types::SnapshotNodes;
use dagnet_server::health::main::note_request::note_request;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Every node of the snapshot; the first reader decodes it within the shared memory budget while the others wait. An API request notes the first snapshot it reads this way.
pub(crate) async fn snapshot_nodes(
    store: &ControlStore,
    snapshot_id: Uuid,
) -> Result<SnapshotNodes, ControlError> {
    note_request(|timings| {
        timings
            .snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert(snapshot_id);
    });
    cached_nodes(&SNAPSHOT_NODES, store, snapshot_id).await
}
