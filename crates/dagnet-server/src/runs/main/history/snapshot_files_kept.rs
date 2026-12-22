//! Which snapshots a local-process location keeps its file copies for.

use std::collections::BTreeSet;

use chrono::TimeDelta;
use uuid::Uuid;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// The snapshots of `location_id`, for any target, whose file copies stay: each current one, each one a queued or running run uses, and each one published, or last run, within `days`.
pub async fn snapshot_files_kept(
    store: &ControlStore,
    location_id: Uuid,
    days: u16,
) -> Result<BTreeSet<Uuid>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let since = transaction.now - TimeDelta::days(i64::from(days));
    let (transaction, rows) = query(
        transaction,
        "SELECT s.snapshot_id FROM {prefix}snapshots s WHERE s.location_id=$1 AND (s.published_at>=$2 \
         OR EXISTS(SELECT 1 FROM {prefix}current_snapshots c WHERE c.snapshot_id=s.snapshot_id) \
         OR EXISTS(SELECT 1 FROM {prefix}runs r WHERE r.snapshot_id=s.snapshot_id \
         AND (r.status IN ('queued','launched','running','unresponsive') OR r.ended_at>=$2)))",
        vec![Parameter::Id(location_id), Parameter::Time(since)],
    )
    .await?;
    commit(transaction).await?;
    rows.iter()
        .map(|row| {
            serde_json::from_value(row["snapshot_id"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))
        })
        .collect()
}
