//! Resolve every physical writer of a pinned snapshot, for work that touches its whole target.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Every node the snapshot writes, so a janitor run waits for the target's builds and they wait for it.
pub(crate) async fn target_write_set(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key FROM sqb_snapshot_nodes WHERE snapshot_id=$1",
        vec![Parameter::Id(snapshot_id)],
    )
    .await?;
    let keys: BTreeSet<String> = rows
        .iter()
        .filter_map(|row| row["node_key"].as_str().map(str::to_owned))
        .collect();
    job_write_set(transaction, snapshot_id, (&keys, &BTreeMap::new())).await
}
