//! A snapshot's every node, decoded once and shared, so concurrent readers never hold more than one copy.

use std::sync::{Arc, PoisonError};

use uuid::Uuid;

use crate::health::main::note_request::note_request;
use crate::snapshots::_helpers::whole_snapshot::{SNAPSHOT_NODES, read_budgeted, slot};
use crate::snapshots::types::SnapshotNodes;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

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
