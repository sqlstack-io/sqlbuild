//! First committed metadata sample per relation and UTC hour wins; samples are not change facts.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::{
    batch_records, begin_ingestion, commit_ingestion, json_row, validate_fields, write_rows,
};
use crate::warehouse_metadata::_helpers::statistics::statistics_event_id;
use crate::warehouse_metadata::models::{
    MetadataBatch, WarehouseStatisticsRecord, WarehouseSyncResponse,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, Parameter};

pub async fn ingest_statistics(
    store: &ControlStore,
    scope: (Uuid, &str),
    batch: &MetadataBatch,
) -> Result<WarehouseSyncResponse, ControlError> {
    let records: Vec<WarehouseStatisticsRecord> = batch_records(batch)?;
    validate_statistics(batch, &records)?;
    let transaction = begin_ingestion(store, scope, (batch.session_id, batch.generation)).await?;
    let mut rows: Vec<Value> = Vec::with_capacity(records.len());
    for record in &records {
        let event_id = statistics_event_id(
            scope,
            (
                record.state_database.as_deref(),
                &record.state_schema,
                &record.name,
            ),
            record.observed_at,
        )?;
        rows.push(json_row(
            &transaction,
            vec![
                ("event_id", Parameter::Id(event_id)),
                (
                    "state_database",
                    Parameter::OptionalText(record.state_database.clone()),
                ),
                ("state_schema", Parameter::Text(record.state_schema.clone())),
                ("relation_name", Parameter::Text(record.name.clone())),
                ("observed_at", Parameter::Time(record.observed_at)),
                ("record_json", Parameter::Json(json!(record))),
            ],
        ));
    }
    let source = transaction.json_rows(
        "$1",
        &[
            ("event_id", "UUID"),
            ("state_database", "TEXT"),
            ("state_schema", "TEXT"),
            ("relation_name", "TEXT"),
            ("observed_at", "TIMESTAMPTZ"),
            ("record_json", "JSONB"),
        ],
    );
    let now = transaction.now;
    let (transaction, inserted) = write_rows(
        transaction,
        &format!(
            "INSERT INTO sqb_warehouse_statistics (event_id,location_id,target,state_database,state_schema,relation_name,observed_at,record_json,received_at) \
             SELECT j.event_id,$2,$3,j.state_database,j.state_schema,j.relation_name,j.observed_at,j.record_json,$4 FROM {source} WHERE true \
             ON CONFLICT (event_id) DO NOTHING RETURNING event_id"
        ),
        (
            rows,
            &[
                Parameter::Id(scope.0),
                Parameter::Text(scope.1.into()),
                Parameter::Time(now),
            ],
        ),
    )
    .await?;
    let applied = !inserted.is_empty();
    commit_ingestion(
        transaction,
        ("sqb_warehouse_statistics", scope.0, scope.1),
        (None, &[], batch.last_page),
        applied,
    )
    .await
}

/// Refuse a page with a blank relation name or schema, a byte count without its basis, or two samples of one relation in one UTC hour.
fn validate_statistics(
    batch: &MetadataBatch,
    records: &[WarehouseStatisticsRecord],
) -> Result<(), ControlError> {
    let mut names: BTreeSet<_> = BTreeSet::new();
    validate_fields(
        batch,
        records.iter().any(|record| {
            record.state_schema.trim().is_empty()
                || record.name.trim().is_empty()
                || record.byte_count.is_some() != record.byte_count_basis.is_some()
                || record
                    .byte_count_basis
                    .as_ref()
                    .is_some_and(|basis| basis.trim().is_empty())
                || !names.insert((
                    (
                        record.state_database.as_deref(),
                        &record.state_schema,
                        &record.name,
                    ),
                    record.observed_at.timestamp().div_euclid(3600),
                ))
        }),
        batch.scan.is_some(),
    )
}
