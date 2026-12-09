//! Decode a newly published snapshot into the shared cache before anyone asks for it.

use uuid::Uuid;

use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::store::models::ControlStore;

/// Decode the snapshot into the shared cache in the background, within the shared memory budget, so its first reader finds it decoded. A failed decode is left for the next reader to retry.
pub(crate) fn warm_snapshot_nodes(store: &ControlStore, snapshot_id: Uuid) {
    let store = store.clone();
    tokio::spawn(async move {
        let _ = snapshot_nodes(&store, snapshot_id).await;
    });
}
