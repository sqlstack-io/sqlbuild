//! Fixed legacy fingerprint keys and validation of bounded source history pages.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sqlbuild_core::constants::FINGERPRINT_TABLE_NAME;
use sqlbuild_recall::records::main::sha256_hex::sha256_hex;
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::{
    fill_record_hashes, json_row, outside_scan, scoped_event_id, validate_fields, write_rows,
};
use crate::warehouse_metadata::_helpers::mirror_pages::record_hash;
use crate::warehouse_metadata::models::{MetadataBatch, WarehouseFingerprintRecord};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::compress::compress;
use dagnet_store::store::main::insert_bodies::insert_bodies;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) fn validate_batch(
    batch: &MetadataBatch,
    records: &[WarehouseFingerprintRecord],
) -> Result<(), ControlError> {
    let invalid = records
        .iter()
        .flat_map(|record| {
            [
                &record.state_schema,
                &record.node_type,
                &record.node_name,
                &record.run_id,
            ]
        })
        .any(|value| value.trim().is_empty());
    let invalid_id = records
        .iter()
        .filter_map(|record| record.event_id.as_deref())
        .any(|value| value.trim().is_empty());
    validate_fields(
        batch,
        invalid || invalid_id,
        outside_scan(
            batch,
            records
                .iter()
                .map(|record| (&record.state_database, &record.state_schema)),
        ),
    )
}

/// Hash fixed predecessor fields only when the warehouse has no persisted identity.
pub(crate) fn source_event_id(record: &WarehouseFingerprintRecord) -> String {
    if let Some(event_id) = &record.event_id {
        return event_id.clone();
    }
    sha256_hex(
        json!([
            "sqlbuild.fingerprint.legacy.v1",
            record.node_type,
            record.node_name,
            record.target_database,
            record.target_schema,
            record.target_name,
            record.run_id,
            record.definition_hash,
            record.version_hash,
            record.schema_fingerprint,
            record.definition,
            record.metadata_json,
            record.ts.format("%Y-%m-%dT%H:%M:%S%.6f+00:00").to_string(),
        ])
        .to_string()
        .as_bytes(),
    )
}

/// Store a page's fingerprints and the definition texts of those the store lacks, in a few statements however many there are; each record's event ID in page order, and whether any fingerprint was new. A fingerprint the store holds keeps its stored row and takes the record hash the location computed for it; a page's repeat of a fingerprint adds nothing to its first record.
pub(crate) async fn insert_fingerprints(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    records: &[WarehouseFingerprintRecord],
) -> Result<(ControlTransaction, Vec<Uuid>, bool), ControlError> {
    let mut keys: Vec<Uuid> = Vec::with_capacity(records.len());
    let mut page: BTreeMap<Uuid, (String, &WarehouseFingerprintRecord)> = BTreeMap::new();
    for record in records {
        let source_event_id = source_event_id(record);
        let event_id = scoped_event_id(
            (location_id, target),
            (
                record.state_database.as_deref(),
                &record.state_schema,
                FINGERPRINT_TABLE_NAME,
            ),
            &source_event_id,
        )?;
        keys.push(event_id);
        page.entry(event_id).or_insert((source_event_id, record));
    }
    let ids: Vec<Value> = page
        .keys()
        .map(|event_id| json_row(&transaction, vec![("event_id", Parameter::Id(*event_id))]))
        .collect();
    let source = transaction.json_rows("$1", &[("event_id", "UUID")]);
    let (transaction, stored) = write_rows(
        transaction,
        &format!(
            "SELECT event_id FROM sqb_warehouse_fingerprints WHERE event_id IN (SELECT j.event_id FROM {source})"
        ),
        (ids, &[]),
    )
    .await?;
    let stored: BTreeSet<String> = stored
        .iter()
        .filter_map(|row| row["event_id"].as_str().map(str::to_owned))
        .collect();
    let mut hashes: Vec<(Uuid, String)> = Vec::new();
    let mut bodies: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut rows: Vec<Value> = Vec::new();
    for (event_id, (source_event_id, record)) in page {
        let hash: String = record_hash(record)?;
        if stored.contains(&event_id.to_string()) {
            hashes.push((event_id, hash));
            continue;
        }
        let definition_text_hash = sha256_hex(record.definition.as_bytes());
        if !bodies.contains_key(&definition_text_hash) {
            bodies.insert(
                definition_text_hash.clone(),
                compress(record.definition.as_bytes())?,
            );
        }
        let mut record_json = json!(record);
        if let Value::Object(object) = &mut record_json {
            object.remove("definition");
        }
        rows.push(json_row(
            &transaction,
            vec![
                ("event_id", Parameter::Id(event_id)),
                ("source_event_id", Parameter::Text(source_event_id)),
                ("observed_at", Parameter::Time(record.ts)),
                (
                    "definition_text_hash",
                    Parameter::Text(definition_text_hash),
                ),
                ("record_json", Parameter::Json(record_json)),
                (
                    "state_database",
                    Parameter::OptionalText(record.state_database.clone()),
                ),
                ("state_schema", Parameter::Text(record.state_schema.clone())),
                ("node_type", Parameter::Text(record.node_type.clone())),
                ("node_name", Parameter::Text(record.node_name.clone())),
                (
                    "target_database",
                    Parameter::OptionalText(record.target_database.clone()),
                ),
                (
                    "target_schema",
                    Parameter::OptionalText(record.target_schema.clone()),
                ),
                (
                    "target_name",
                    Parameter::OptionalText(record.target_name.clone()),
                ),
                ("record_hash", Parameter::Text(hash)),
            ],
        ));
    }
    let transaction = insert_bodies(
        transaction,
        ("sqb_source_texts", "text_hash"),
        ControlTransaction::body_rows(bodies),
    )
    .await?;
    let columns: [(&str, &str); 13] = [
        ("event_id", "UUID"),
        ("source_event_id", "TEXT"),
        ("observed_at", "TIMESTAMPTZ"),
        ("definition_text_hash", "TEXT"),
        ("record_json", "JSONB"),
        ("state_database", "TEXT"),
        ("state_schema", "TEXT"),
        ("node_type", "TEXT"),
        ("node_name", "TEXT"),
        ("target_database", "TEXT"),
        ("target_schema", "TEXT"),
        ("target_name", "TEXT"),
        ("record_hash", "TEXT"),
    ];
    let source = transaction.json_rows("$1", &columns);
    let names: Vec<&str> = columns[1..].iter().map(|(column, _)| *column).collect();
    let selected: Vec<String> = names.iter().map(|column| format!("j.{column}")).collect();
    let now = transaction.now;
    let (transaction, inserted) = write_rows(
        transaction,
        &format!(
            "INSERT INTO sqb_warehouse_fingerprints (event_id,location_id,target,received_at,{}) \
             SELECT j.event_id,$2,$3,$4,{} FROM {source} WHERE true \
             ON CONFLICT (event_id) DO NOTHING RETURNING event_id",
            names.join(","),
            selected.join(",")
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
    let transaction = fill_record_hashes(transaction, "sqb_warehouse_fingerprints", hashes).await?;
    Ok((transaction, keys, !inserted.is_empty()))
}
