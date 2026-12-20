//! Import bounded fingerprint history without conflating semantic and exact-content hashes.

use uuid::Uuid;

use crate::warehouse_metadata::_helpers::fingerprints::{insert_fingerprints, validate_batch};
use crate::warehouse_metadata::_helpers::ingestion::{
    batch_records, begin_ingestion, commit_ingestion,
};
use crate::warehouse_metadata::models::{
    MetadataBatch, WarehouseFingerprintRecord, WarehouseSyncResponse,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub async fn ingest_fingerprints(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    batch: &MetadataBatch,
) -> Result<WarehouseSyncResponse, ControlError> {
    let records: Vec<WarehouseFingerprintRecord> = batch_records(batch)?;
    validate_batch(batch, &records)?;
    let transaction = begin_ingestion(
        store,
        (location_id, target),
        (batch.session_id, batch.generation),
    )
    .await?;
    let (transaction, keys, applied) =
        insert_fingerprints(transaction, (location_id, target), &records).await?;
    commit_ingestion(
        transaction,
        ("sqb_warehouse_fingerprints", location_id, target),
        (batch.scan.as_ref(), &keys, batch.last_page),
        applied,
    )
    .await
}
