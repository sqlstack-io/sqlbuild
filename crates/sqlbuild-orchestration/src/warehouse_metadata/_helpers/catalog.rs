//! The current catalog projection and its paged namespace reads.

use std::collections::BTreeSet;

use serde_json::Value;
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::{outside_scan, validate_fields, write_rows};
use crate::warehouse_metadata::_helpers::mirror_pages::page_tail;
use crate::warehouse_metadata::constants::MAX_HISTORY_RECORDS;
use crate::warehouse_metadata::models::{
    CatalogObservation, CatalogPage, CatalogQuery, MetadataBatch, WarehouseCatalogRecord,
    WarehouseMirrorCursor,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

pub(crate) fn validate_catalog(
    batch: &MetadataBatch,
    records: &[WarehouseCatalogRecord],
) -> Result<(), ControlError> {
    let mut names: BTreeSet<&String> = BTreeSet::new();
    validate_fields(
        batch,
        records.iter().any(|record| {
            record.name.trim().is_empty()
                || record.relation_type.trim().is_empty()
                || !names.insert(&record.name)
        }),
        batch.scan.is_none()
            || outside_scan(
                batch,
                records
                    .iter()
                    .map(|record| (&record.state_database, &record.state_schema)),
            ),
    )?;
    for record in records {
        if record
            .columns
            .iter()
            .flatten()
            .any(|column| column.name.trim().is_empty() || column.data_type.trim().is_empty())
        {
            return Err(ControlError::Invalid(
                "catalog columns need nonempty names and types".into(),
            ));
        }
    }
    Ok(())
}

/// Project a page's catalog `rows`, from `json_row`, observed and received now; a relation whose stored record is the same keeps its row and times. A relation in `unread`, whose columns the sync could not read, is stored only when no row holds it, so it never replaces columns read before. The relations written.
pub(crate) async fn project_catalog_records(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    (rows, unread): (Vec<Value>, Vec<Value>),
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let mut written: Vec<Row> = Vec::new();
    let mut transaction = transaction;
    for (rows, conflict) in [
        (
            rows,
            "DO UPDATE SET \
             observed_at=excluded.observed_at,record_json=excluded.record_json,received_at=excluded.received_at \
             WHERE sqb_warehouse_catalog.record_json<>excluded.record_json",
        ),
        (unread, "DO NOTHING"),
    ] {
        if rows.is_empty() {
            continue;
        }
        let source = transaction.json_rows(
            "$1",
            &[
                ("event_id", "UUID"),
                ("state_database", "TEXT"),
                ("state_schema", "TEXT"),
                ("record_json", "JSONB"),
            ],
        );
        let now = transaction.now;
        let (next, rows) = write_rows(
            transaction,
            &format!(
                "INSERT INTO sqb_warehouse_catalog (event_id,location_id,target,state_database,state_schema,observed_at,record_json,received_at) \
                 SELECT j.event_id,$2,$3,j.state_database,j.state_schema,$4,j.record_json,$4 FROM {source} WHERE true \
                 ON CONFLICT (event_id) {conflict} RETURNING event_id"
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
        transaction = next;
        written.extend(rows);
    }
    Ok((transaction, written))
}

pub(crate) async fn read_catalog_page(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    options: &CatalogQuery,
) -> Result<(ControlTransaction, CatalogPage), ControlError> {
    if options.schema.trim().is_empty()
        || options.after_observed_at.is_some() != options.after_event_id.is_some()
    {
        return Err(ControlError::Invalid(
            "catalog reads require a namespace and both cursor fields or neither".into(),
        ));
    }
    let limit = options
        .limit
        .unwrap_or(100)
        .clamp(1, MAX_HISTORY_RECORDS as u32) as usize;
    let parameters = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Text(options.schema.clone()),
    ];
    let (parameters, tail) = page_tail(
        parameters,
        options.database.as_ref(),
        (options.after_observed_at, options.after_event_id),
        limit,
    );
    let (transaction, records) = query_records(
        transaction,
        &format!(
            "SELECT event_id,observed_at,record_json AS record FROM sqb_warehouse_catalog \
            WHERE location_id=$1 AND target=$2 AND state_schema=$3 AND record_json ->> 'work_relation' IS NULL{tail}"
        ),
        parameters,
    )
    .await?;
    let records: Vec<CatalogObservation> = records;
    let next_after = (records.len() == limit)
        .then(|| records.last())
        .flatten()
        .map(|record| WarehouseMirrorCursor {
            observed_at: record.observed_at,
            event_id: record.event_id,
        });
    Ok((
        transaction,
        CatalogPage {
            records,
            next_after,
        },
    ))
}
