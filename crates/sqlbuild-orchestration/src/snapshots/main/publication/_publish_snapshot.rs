//! Publish a complete generation and its current pointer: bodies the store lacks first, a bounded chunk per writer turn, then the generation in one short transaction.

use std::collections::BTreeMap;

use serde_json::Value;
use uuid::Uuid;

use crate::declarations::main::publish_definitions::publish_definitions;
use crate::declarations::main::snapshot_definitions::snapshot_definitions;
use crate::snapshots::_helpers::preparation::prepare_snapshot;
use crate::snapshots::_helpers::publication::{membership, snapshot_bodies, store_contents};
use crate::snapshots::_helpers::staging::{insert_missing_bodies, stage_bodies};
use crate::snapshots::models::{PreparedSnapshot, SnapshotInput, SnapshotRecord};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{Change, ControlStore, ControlTransaction, Parameter, TransactionMode};

pub(crate) async fn publish_snapshot_with_defaults(
    store: &ControlStore,
    input: &SnapshotInput,
    pause_new_triggers: bool,
) -> Result<SnapshotRecord, ControlError> {
    let definitions = snapshot_definitions(input)?;
    let prepared: PreparedSnapshot = prepare_snapshot(input)?;
    let bodies = snapshot_bodies(&prepared.nodes, &prepared.documents);
    let transaction = require_newer(begin(store, TransactionMode::Read).await?, input).await?;
    stage_bodies(transaction, &bodies).await?;
    let rows = membership(&prepared.nodes);
    let transaction = require_newer(begin(store, TransactionMode::Publish).await?, input).await?;
    let (mut transaction, previous) = current_hashes(transaction, input).await?;
    let record = SnapshotRecord {
        snapshot_id: Uuid::now_v7(),
        location_id: input.location_id,
        target: input.target.clone(),
        generation: input.generation,
        manifest_digest: prepared.manifest_digest.clone(),
        published_at: transaction.now,
    };
    (transaction, _) = query(transaction,
        "INSERT INTO sqb_snapshots (snapshot_id, location_id, target, generation, git_revision, git_dirty, git_author, image_id, \
         environment_hash, sqb_version, manifest_digest, published_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)", vec![
            Parameter::Id(record.snapshot_id), Parameter::Id(input.location_id), Parameter::Text(input.target.clone()),
            Parameter::Integer(input.generation), Parameter::OptionalText(input.git_revision.clone()), Parameter::Boolean(input.git_dirty),
            Parameter::OptionalText(input.git_author.clone()), Parameter::OptionalText(input.image_id.clone()),
            Parameter::Text(input.environment_hash.clone()), Parameter::Text(input.sqb_version.clone()),
            Parameter::Text(record.manifest_digest.clone()), Parameter::Time(record.published_at),
        ]).await?;
    transaction = insert_missing_bodies(transaction, &bodies).await?;
    transaction = store_contents(
        transaction,
        record.snapshot_id,
        (&prepared, rows),
        &previous,
    )
    .await?;
    (transaction, _) = query(
        transaction,
        "INSERT INTO sqb_current_snapshots (location_id, target, snapshot_id) VALUES ($1,$2,$3) \
         ON CONFLICT (location_id, target) DO UPDATE SET snapshot_id=excluded.snapshot_id",
        vec![
            Parameter::Id(input.location_id),
            Parameter::Text(input.target.clone()),
            Parameter::Id(record.snapshot_id),
        ],
    )
    .await?;
    transaction =
        publish_definitions(transaction, &record, definitions, pause_new_triggers).await?;
    transaction
        .changes
        .insert(Change::Snapshot(input.location_id, input.target.clone()));
    commit(transaction).await?;
    Ok(record)
}

/// `transaction` once the location's current snapshot for the target is older than `input`'s generation; a stale generation changes nothing.
async fn require_newer(
    transaction: ControlTransaction,
    input: &SnapshotInput,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, previous) = query(transaction,
        "SELECT s.generation FROM sqb_current_snapshots c JOIN sqb_snapshots s ON s.snapshot_id=c.snapshot_id \
         WHERE c.location_id=$1 AND c.target=$2",
        vec![Parameter::Id(input.location_id), Parameter::Text(input.target.clone())]).await?;
    if previous
        .first()
        .and_then(|row| row.get("generation"))
        .and_then(Value::as_i64)
        .is_some_and(|generation| generation >= input.generation)
    {
        return Err(ControlError::StaleGeneration);
    }
    Ok(transaction)
}

/// Each node's hash in the location's current snapshot for the target, by node key.
async fn current_hashes(
    transaction: ControlTransaction,
    input: &SnapshotInput,
) -> Result<(ControlTransaction, BTreeMap<String, String>), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT n.node_key, n.node_hash FROM sqb_snapshot_nodes n JOIN sqb_current_snapshots c ON c.snapshot_id=n.snapshot_id \
         WHERE c.location_id=$1 AND c.target=$2",
        vec![Parameter::Id(input.location_id), Parameter::Text(input.target.clone())]).await?;
    let hashes: BTreeMap<String, String> = rows
        .into_iter()
        .map(|row| {
            (
                row["node_key"].as_str().unwrap_or_default().into(),
                row["node_hash"].as_str().unwrap_or_default().into(),
            )
        })
        .collect();
    Ok((transaction, hashes))
}
