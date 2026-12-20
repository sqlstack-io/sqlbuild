//! Persist source identities; only legacy rows use a fixed observation-key fallback.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sqlbuild_core::constants::SOURCE_FRESHNESS_TABLE_NAME;
use sqlbuild_state::freshness::main::event_id::event_id as legacy_event_id;
use sqlbuild_state::freshness::models::FreshnessEventIdentity;
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::freshness::validate_batch;
use crate::warehouse_metadata::_helpers::ingestion::{
    batch_records, begin_ingestion, commit_ingestion, fill_record_hashes, json_row,
    scoped_event_id, write_rows,
};
use crate::warehouse_metadata::_helpers::mirror_pages::record_hash;
use crate::warehouse_metadata::models::{
    MetadataBatch, WarehouseFreshnessRecord, WarehouseSyncResponse,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, Parameter};

pub async fn ingest_source_freshness(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    batch: &MetadataBatch,
) -> Result<WarehouseSyncResponse, ControlError> {
    let records: Vec<WarehouseFreshnessRecord> = batch_records(batch)?;
    validate_batch(batch, &records)?;
    let transaction = begin_ingestion(
        store,
        (location_id, target),
        (batch.session_id, batch.generation),
    )
    .await?;
    let (keys, page) = page_event_ids((location_id, target), &records)?;
    let mut rows: Vec<Value> = Vec::with_capacity(page.len());
    let mut hashes: Vec<(Uuid, String)> = Vec::with_capacity(page.len());
    for (event_id, record) in page {
        let hash: String = record_hash(record)?;
        rows.push(json_row(
            &transaction,
            vec![
                ("event_id", Parameter::Id(event_id)),
                ("observed_at", Parameter::Time(record.observed_at)),
                ("record_json", Parameter::Json(json!(record))),
                (
                    "state_database",
                    Parameter::OptionalText(record.state_database.clone()),
                ),
                ("state_schema", Parameter::Text(record.state_schema.clone())),
                ("record_hash", Parameter::Text(hash.clone())),
            ],
        ));
        hashes.push((event_id, hash));
    }
    let source = transaction.json_rows(
        "$1",
        &[
            ("event_id", "UUID"),
            ("observed_at", "TIMESTAMPTZ"),
            ("record_json", "JSONB"),
            ("state_database", "TEXT"),
            ("state_schema", "TEXT"),
            ("record_hash", "TEXT"),
        ],
    );
    let now = transaction.now;
    let (transaction, inserted) = write_rows(
        transaction,
        &format!(
            "INSERT INTO sqb_warehouse_freshness (event_id,location_id,target,observed_at,record_json,received_at,state_database,state_schema,record_hash) \
             SELECT j.event_id,$2,$3,j.observed_at,j.record_json,$4,j.state_database,j.state_schema,j.record_hash FROM {source} WHERE true \
             ON CONFLICT (event_id) DO NOTHING RETURNING event_id"
        ),
        (
            rows,
            &[
                Parameter::Id(location_id),
                Parameter::Text(target.into()),
                Parameter::Time(now),
            ],
        ),
    )
    .await?;
    let transaction = fill_record_hashes(transaction, "sqb_warehouse_freshness", hashes).await?;
    let applied = !inserted.is_empty();
    commit_ingestion(
        transaction,
        ("sqb_warehouse_freshness", location_id, target),
        (batch.scan.as_ref(), &keys, batch.last_page),
        applied,
    )
    .await
}

/// Each record's event ID, scoped to the location and target, in page order, and the first record of each ID: a page can carry one observation twice.
fn page_event_ids<'a>(
    (location_id, target): (Uuid, &str),
    records: &'a [WarehouseFreshnessRecord],
) -> Result<(Vec<Uuid>, BTreeMap<Uuid, &'a WarehouseFreshnessRecord>), ControlError> {
    let mut keys: Vec<Uuid> = Vec::with_capacity(records.len());
    let mut page: BTreeMap<Uuid, &WarehouseFreshnessRecord> = BTreeMap::new();
    for record in records {
        let source_event_id = record.event_id.clone().unwrap_or_else(|| {
            legacy_event_id(&FreshnessEventIdentity {
                source_name: &record.source_name,
                target_database: record.target_database.as_deref(),
                target_schema: record.target_schema.as_deref(),
                target_name: record.target_name.as_deref(),
                run_id: &record.run_id,
                strategy: &record.strategy,
                value_kind: &record.value_kind,
                data_version_hash: &record.data_version_hash,
                observed_at: &record
                    .observed_at
                    .format("%Y-%m-%dT%H:%M:%S%.6f+00:00")
                    .to_string(),
            })
        });
        let event_id = scoped_event_id(
            (location_id, target),
            (
                record.state_database.as_deref(),
                &record.state_schema,
                SOURCE_FRESHNESS_TABLE_NAME,
            ),
            &source_event_id,
        )?;
        keys.push(event_id);
        page.entry(event_id).or_insert(record);
    }
    Ok((keys, page))
}
