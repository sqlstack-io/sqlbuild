//! A snapshot's nodes when a reader has already decoded them, read without decoding.

use std::sync::PoisonError;

use uuid::Uuid;

use crate::snapshots::_helpers::whole_snapshot::SNAPSHOT_NODES;
use crate::snapshots::types::SnapshotNodes;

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
