//! Publish a complete generation and its current pointer: bodies the store lacks first, a bounded chunk per writer turn, then the generation in one short transaction.

use uuid::Uuid;

use crate::declarations::main::definitions::publish_definitions::publish_definitions;
use crate::declarations::main::definitions::snapshot_definitions::snapshot_definitions;
use crate::snapshots::_helpers::preparation::prepare_snapshot;
use crate::snapshots::models::SnapshotInput;
use dagnet_core::snapshot::models::PreparedSnapshot;
use dagnet_server::changes::models::Change;
use dagnet_store::snapshots::main::stage_snapshot::stage_snapshot;
use dagnet_store::snapshots::main::store_snapshot::store_snapshot;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter};

pub(crate) async fn publish_snapshot_with_defaults(
    store: &ControlStore,
    input: &SnapshotInput,
    pause_new_triggers: bool,
    publication: Option<Uuid>,
) -> Result<SnapshotRecord, ControlError> {
    let definitions = snapshot_definitions(input)?;
    let prepared: PreparedSnapshot = prepare_snapshot(input, &input.documents)?;
    let (mut transaction, staged) = stage_snapshot(
        store,
        (input.location_id, &input.target),
        input.generation,
        &prepared,
    )
    .await?;
    if let Some(id) = publication {
        let target = dagnet_store::snapshots::models::Target {
            location_id: input.location_id,
            target: input.target.clone(),
            allow_named_snapshots: false,
        };
        let source;
        (transaction, source) =
            dagnet_store::snapshots::main::record_publication::record_publication(
                transaction,
                (&target, dagnet_store::snapshots::constants::DEFAULT, id),
                Ok(input.generation),
            )
            .await?;
        if input.git_revision != source.commit
            || input.git_dirty != source.dirty
            || input.git_author.is_some()
        {
            return Err(ControlError::Invalid(
                "Checkout provenance does not match the pending publication".into(),
            ));
        }
    }
    let record = SnapshotRecord {
        snapshot_id: publication.unwrap_or_else(Uuid::now_v7),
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
    transaction = store_snapshot(transaction, record.snapshot_id, staged).await?;
    transaction =
        publish_definitions(transaction, &record, definitions, pause_new_triggers).await?;
    transaction
        .changes
        .insert(Change::Snapshot(input.location_id, input.target.clone()));
    commit(transaction).await?;
    super::_warm_snapshot_nodes::warm_snapshot_nodes(store, record.snapshot_id);
    Ok(record)
}

use dagnet_server::platform::models::SnapshotRecord;
