//! Resolve every physical writer of a pinned snapshot, for work that touches its whole target.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use dagnet_server::snapshots::main::read_snapshot_keys::read_snapshot_keys;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Every node the snapshot writes, so a janitor run waits for the target's builds and they wait for it.
pub(crate) async fn target_write_set(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, keys) = read_snapshot_keys(transaction, snapshot_id).await?;
    job_write_set(transaction, snapshot_id, (&keys, &BTreeMap::new())).await
}
