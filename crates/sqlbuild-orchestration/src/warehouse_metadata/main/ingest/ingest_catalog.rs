//! A full catalog scan replaces its namespace, never inferring relation existence otherwise.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::catalog::{project_catalog_records, validate_catalog};
use crate::warehouse_metadata::_helpers::ingestion::{
    batch_records, begin_ingestion, commit_ingestion, json_row, scoped_event_id,
};
use crate::warehouse_metadata::constants::{CATALOG_EVENT_TABLE, CATALOG_MIRROR};
use crate::warehouse_metadata::models::{
    MetadataBatch, WarehouseCatalogRecord, WarehouseSyncResponse,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, Parameter};

pub async fn ingest_catalog(
    store: &ControlStore,
    scope: (Uuid, &str),
    batch: &MetadataBatch,
) -> Result<WarehouseSyncResponse, ControlError> {
    let records: Vec<WarehouseCatalogRecord> = batch_records(batch)?;
    validate_catalog(batch, &records)?;
    let transaction = begin_ingestion(store, scope, (batch.session_id, batch.generation)).await?;
    let mut keys: Vec<Uuid> = Vec::with_capacity(records.len());
    let (mut rows, mut unread): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    for record in &records {
        let relation_id = scoped_event_id(
            scope,
            (
                record.state_database.as_deref(),
                &record.state_schema,
                CATALOG_EVENT_TABLE,
            ),
            &record.name,
        )?;
        keys.push(relation_id);
        let projected: &mut Vec<Value> = if record.columns.is_some() {
            &mut rows
        } else {
            &mut unread
        };
        projected.push(json_row(
            &transaction,
            vec![
                ("event_id", Parameter::Id(relation_id)),
                (
                    "state_database",
                    Parameter::OptionalText(record.state_database.clone()),
                ),
                ("state_schema", Parameter::Text(record.state_schema.clone())),
                ("record_json", Parameter::Json(json!(record))),
            ],
        ));
    }
    let (transaction, projected) =
        project_catalog_records(transaction, scope, (rows, unread)).await?;
    let applied = !projected.is_empty();
    commit_ingestion(
        transaction,
        (CATALOG_MIRROR, scope.0, scope.1),
        (batch.scan.as_ref(), &keys, batch.last_page),
        applied,
    )
    .await
}
