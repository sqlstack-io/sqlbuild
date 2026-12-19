//! Mirror compatibility-view history, never an assertion about current relation existence.

use serde_json::json;
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::events::ingest_events;
use crate::warehouse_metadata::_helpers::ingestion::batch_records;
use crate::warehouse_metadata::models::{
    MetadataBatch, StateEventImport, WarehouseOldNameRecord, WarehouseStateLocation,
    WarehouseSyncResponse,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, Parameter};

pub async fn ingest_old_name_views(
    store: &ControlStore,
    scope: (Uuid, &str),
    batch: &MetadataBatch,
) -> Result<WarehouseSyncResponse, ControlError> {
    let records: Vec<WarehouseOldNameRecord> = batch_records(batch)?;
    ingest_events(
        store,
        scope,
        batch,
        (
            records
                .iter()
                .map(|record| StateEventImport {
                    source_id: record.event_id.clone(),
                    location: WarehouseStateLocation {
                        database: record.state_database.clone(),
                        schema: record.state_schema.clone(),
                    },
                    observed_at: record.created_at,
                    columns: vec![
                        (
                            "target_name",
                            Parameter::OptionalText(record.target_name.clone()),
                        ),
                        (
                            "migration_event_id",
                            Parameter::Text(record.migration_event_id.clone()),
                        ),
                        ("event_type", Parameter::Text(record.event_type.clone())),
                    ],
                    record_json: json!(record),
                })
                .collect(),
            records
                .iter()
                .flat_map(|record| {
                    [
                        &record.event_id,
                        &record.state_schema,
                        &record.migration_event_id,
                        &record.destination_model,
                        &record.new_schema,
                        &record.new_name,
                    ]
                })
                .any(|value| value.trim().is_empty()),
        ),
    )
    .await
}
