//! Stage bodies in short writer turns, then check the generation again under the publication lock.

use dagnet_core::snapshot::models::PreparedSnapshot;
use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::_helpers::publication::membership;
use crate::snapshots::_helpers::staging::stage_bodies;
use crate::snapshots::models::StagedSnapshot;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// Return the open publication transaction in which the host writes its generation header.
pub async fn stage_snapshot<'a>(
    store: &ControlStore,
    (location_id, target): (Uuid, &'a str),
    generation: i64,
    prepared: &'a PreparedSnapshot,
) -> Result<(ControlTransaction, StagedSnapshot<'a>), ControlError> {
    let bodies = prepared.bodies();
    let transaction = require_newer(
        begin(store, TransactionMode::Read).await?,
        location_id,
        target,
        generation,
    )
    .await?;
    stage_bodies(transaction, &bodies).await?;
    let rows = membership(&prepared.nodes);
    let transaction = require_newer(
        begin(store, TransactionMode::Publish).await?,
        location_id,
        target,
        generation,
    )
    .await?;
    Ok((
        transaction,
        StagedSnapshot {
            location_id,
            target,
            prepared,
            bodies,
            rows,
        },
    ))
}

async fn require_newer(
    transaction: ControlTransaction,
    location_id: Uuid,
    target: &str,
    generation: i64,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, previous) = query(transaction,
        "SELECT s.generation FROM {prefix}current_snapshots c JOIN {prefix}snapshots s ON s.snapshot_id=c.snapshot_id \
         WHERE c.location_id=$1 AND c.target=$2",
        vec![Parameter::Id(location_id), Parameter::Text(target.to_owned())]).await?;
    if previous
        .first()
        .and_then(|row| row.get("generation"))
        .and_then(Value::as_i64)
        .is_some_and(|current| current >= generation)
    {
        return Err(ControlError::StaleGeneration);
    }
    Ok(transaction)
}
