//! Which snapshots a local-process location keeps its file copies for.

use std::collections::BTreeSet;

use chrono::TimeDelta;
use uuid::Uuid;

use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// The snapshots of `location_id` and `target` whose file copies stay: the current one, each one a queued or running run uses, and each one published, or last run, within `days`.
pub async fn snapshot_files_kept(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    days: u16,
) -> Result<BTreeSet<Uuid>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let since = transaction.now - TimeDelta::days(i64::from(days));
    let (transaction, rows) = query(
        transaction,
        "SELECT s.snapshot_id FROM sqb_snapshots s WHERE s.location_id=$1 AND s.target=$2 AND (s.published_at>=$3 \
         OR EXISTS(SELECT 1 FROM sqb_current_snapshots c WHERE c.snapshot_id=s.snapshot_id) \
         OR EXISTS(SELECT 1 FROM sqb_runs r WHERE r.snapshot_id=s.snapshot_id \
         AND (r.status IN ('queued','launched','running','unresponsive') OR r.ended_at>=$3)))",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
            Parameter::Time(since),
        ],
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
