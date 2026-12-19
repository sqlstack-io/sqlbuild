//! One fenced, atomic persistence path for immutable warehouse events with typed filter columns: a page is one writer turn of a few statements.

use serde_json::Value;
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::{
    begin_ingestion, commit_ingestion, json_row, outside_scan, scoped_event_id, validate_fields,
    write_rows,
};
use crate::warehouse_metadata::_helpers::mirror_pages::record_hash;
use crate::warehouse_metadata::models::{MetadataBatch, StateEventImport, WarehouseSyncResponse};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter};

/// Mirror a state-history page; a source id keeps its earliest row (its latest for kinds whose `mirror_keeps_latest` holds), then its smallest record text in byte order. SQLite and PostgreSQL format that text differently, so on an exact tie each store is deterministic but they may keep different rows; a store migration rebuilds the mirror.
pub(crate) async fn ingest_events(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    batch: &MetadataBatch,
    (records, invalid_identity): (Vec<StateEventImport>, bool),
) -> Result<WarehouseSyncResponse, ControlError> {
    validate_fields(
        batch,
        invalid_identity,
        outside_scan(
            batch,
            records
                .iter()
                .map(|record| (&record.location.database, &record.location.schema)),
        ),
    )?;
    let table = batch.kind.mirror_table();
    let source_table = batch.kind.source_table().ok_or_else(|| {
        ControlError::Invalid(format!(
            "{} is not a state-table history",
            batch.kind.as_str()
        ))
    })?;
    let filters: Vec<(&'static str, &'static str)> =
        records.first().map_or_else(Vec::new, |record| {
            record
                .columns
                .iter()
                .map(|(column, value)| (*column, value.postgres_type()))
                .collect()
        });
    let transaction = begin_ingestion(
        store,
        (location_id, target),
        (batch.session_id, batch.generation),
    )
    .await?;
    let mut keys: Vec<Uuid> = Vec::with_capacity(records.len());
    let mut rows: Vec<Value> = Vec::with_capacity(records.len());
    for record in records {
        let event_id = scoped_event_id(
            (location_id, target),
            (
                record.location.database.as_deref(),
                &record.location.schema,
                source_table,
            ),
            &record.source_id,
        )?;
        keys.push(event_id);
        let mut cells: Vec<(&str, Parameter)> = vec![
            ("event_id", Parameter::Id(event_id)),
            ("observed_at", Parameter::Time(record.observed_at)),
            (
                "state_database",
                Parameter::OptionalText(record.location.database),
            ),
            ("state_schema", Parameter::Text(record.location.schema)),
            (
                "record_hash",
                Parameter::Text(record_hash(&record.record_json)?),
            ),
            ("record_json", Parameter::Json(record.record_json)),
        ];
        cells.extend(record.columns);
        rows.push(json_row(&transaction, cells));
    }
    let (transaction, applied) = upsert_events(
        transaction,
        (table, location_id, target),
        (&filters, batch.kind.mirror_keeps_latest()),
        rows,
    )
    .await?;
    commit_ingestion(
        transaction,
        (table, location_id, target),
        (batch.scan.as_ref(), &keys, batch.last_page),
        applied,
    )
    .await
}

/// Upsert a page's `rows` into `table` in a few statements: per source id the page's own winner, its earliest row (its latest when `keeps_latest`) then its smallest record text in byte order, replaces the stored row by the same rule, and a stored row kept over it takes its record hash. Whether any row was written.
async fn upsert_events(
    transaction: ControlTransaction,
    (table, location_id, target): (&str, Uuid, &str),
    (filters, keeps_latest): (&[(&'static str, &'static str)], bool),
    rows: Vec<Value>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let mut columns: Vec<(&str, &str)> = vec![
        ("event_id", "UUID"),
        ("observed_at", "TIMESTAMPTZ"),
        ("state_database", "TEXT"),
        ("state_schema", "TEXT"),
    ];
    columns.extend_from_slice(filters);
    columns.extend([("record_hash", "TEXT"), ("record_json", "JSONB")]);
    let record_text = if transaction.is_postgres() {
        "record_json::text COLLATE \"C\""
    } else {
        "record_json"
    };
    let (order, wins) = if keeps_latest {
        ("DESC", ">")
    } else {
        ("ASC", "<")
    };
    let page = format!(
        "(SELECT j.*, ROW_NUMBER() OVER (PARTITION BY j.event_id ORDER BY j.observed_at {order}, j.{record_text}) AS place \
         FROM {}) AS page",
        transaction.json_rows("$1", &columns)
    );
    let names: Vec<&str> = columns[1..].iter().map(|(column, _)| *column).collect();
    let selected: Vec<String> = names
        .iter()
        .map(|column| format!("page.{column}"))
        .collect();
    let replaced: Vec<String> = names
        .iter()
        .chain(&["received_at"])
        .map(|column| format!("{column}=excluded.{column}"))
        .collect();
    let now = transaction.now;
    let (transaction, written) = write_rows(
        transaction,
        &format!(
            "INSERT INTO {table} (event_id,location_id,target,{},received_at) \
             SELECT page.event_id,$2,$3,{},$4 FROM {page} WHERE page.place=1 \
             ON CONFLICT (event_id) DO UPDATE SET {} \
             WHERE excluded.observed_at{wins}{table}.observed_at OR (excluded.observed_at={table}.observed_at \
             AND excluded.{record_text}<{table}.{record_text}) RETURNING event_id",
            names.join(","),
            selected.join(","),
            replaced.join(",")
        ),
        (
            rows.clone(),
            &[
                Parameter::Id(location_id),
                Parameter::Text(target.into()),
                Parameter::Time(now),
            ],
        ),
    )
    .await?;
    let (transaction, _) = write_rows(
        transaction,
        &format!(
            "UPDATE {table} SET record_hash=page.record_hash FROM {page} WHERE page.place=1 \
             AND {table}.event_id=page.event_id \
             AND ({table}.record_hash IS NULL OR {table}.record_hash<>page.record_hash)"
        ),
        (rows, &[]),
    )
    .await?;
    Ok((transaction, !written.is_empty()))
}
