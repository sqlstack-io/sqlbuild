//! A snapshot's every node, decoded once and shared, so concurrent readers never hold more than one copy.

use std::sync::{Arc, PoisonError};

use uuid::Uuid;

use crate::snapshots::_helpers::whole_snapshot::{SNAPSHOT_NODES, read_budgeted, slot};
use crate::snapshots::types::SnapshotNodes;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Every node of the snapshot; the first reader decodes it within the shared memory budget while the others wait.
pub(crate) async fn snapshot_nodes(
    store: &ControlStore,
    snapshot_id: Uuid,
) -> Result<SnapshotNodes, ControlError> {
    let cell = slot(&SNAPSHOT_NODES, snapshot_id);
    let nodes = cell
        .get_or_try_init(|| async {
            let read = read_budgeted(&SNAPSHOT_NODES, store, snapshot_id);
            #[cfg(test)]
            let read = crate::store::_helpers::statement_count::STATEMENTS
                .scope(std::cell::Cell::new(0), read);
            Ok::<_, ControlError>(Arc::new(read.await?))
        })
        .await?;
    Ok(Arc::clone(nodes))
}

/// Every node of the snapshot when another reader has already decoded it; never decodes, waits or changes which snapshot the cache keeps, so a caller holding the writer lock can use it.
pub(crate) fn decoded_snapshot_nodes(snapshot_id: Uuid) -> Option<SnapshotNodes> {
    let cells = SNAPSHOT_NODES
        .slots
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    cells
        .slots
        .iter()
        .find(|slot| slot.snapshot_id == snapshot_id)
        .and_then(|slot| slot.cell.get().cloned())
}
