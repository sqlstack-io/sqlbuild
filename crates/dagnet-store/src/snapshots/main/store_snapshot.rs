//! Publish a staged snapshot in the same transaction as its host's header and declarations.

use uuid::Uuid;

use crate::snapshots::_helpers::publication::store_contents;
use crate::snapshots::_helpers::staging::insert_missing_bodies;
use crate::snapshots::models::StagedSnapshot;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Repair bodies collected during staging, store the difference and advance the current pointer.
pub async fn store_snapshot(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    staged: StagedSnapshot<'_>,
) -> Result<ControlTransaction, ControlError> {
    let transaction = insert_missing_bodies(transaction, &staged.bodies).await?;
    let transaction = store_contents(
        transaction,
        (snapshot_id, staged.location_id, staged.target),
        staged.prepared,
        staged.rows,
    )
    .await?;
    let (transaction, _) = query(
        transaction,
        "INSERT INTO {prefix}current_snapshots (location_id, target, snapshot_id) VALUES ($1,$2,$3) \
         ON CONFLICT (location_id, target) DO UPDATE SET snapshot_id=excluded.snapshot_id",
        vec![
            Parameter::Id(staged.location_id),
            Parameter::Text(staged.target.to_owned()),
            Parameter::Id(snapshot_id),
        ],
    )
    .await?;
    Ok(transaction)
}
