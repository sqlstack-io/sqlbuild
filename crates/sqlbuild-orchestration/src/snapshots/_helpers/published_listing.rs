//! A target's publications as a person browses them, from their stored rows.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use crate::declarations::models::JobDefinition;
use crate::snapshots::_helpers::change_details::with_detail;
use crate::snapshots::constants::JOB_WAREHOUSE_SETTING;
use crate::snapshots::main::reads::named_warehouse::named_warehouse;
use crate::snapshots::models::{
    ConnectionDetails, EffectiveWarehouse, PublishedChange, PublishedSnapshot, WarehouseOrigin,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::decompress::decompress;
use dagnet_store::store::types::Row;

/// Each publication's changes, a changed node's with what changed when both its stored definitions remain; role names stay hidden from people who cannot assign roles.
pub(crate) fn published_changes(
    rows: Vec<Row>,
    (names_roles, definitions): (bool, &BTreeMap<String, Value>),
) -> Result<BTreeMap<Uuid, Vec<PublishedChange>>, ControlError> {
    let mut changes: BTreeMap<Uuid, Vec<PublishedChange>> = BTreeMap::new();
    for row in rows {
        let snapshot_id = id_of(&row)?;
        let stored = |key: &str| definitions.get(row[key].as_str().unwrap_or_default());
        let compared = stored("before_hash").zip(stored("after_hash"));
        let mut change: PublishedChange = decode_row(row)?;
        if let Some(definitions) = compared {
            change = with_detail(change, definitions);
        }
        if !names_roles && change.subject_key.starts_with("role:") {
            change.subject_key = "role:".into();
        }
        changes.entry(snapshot_id).or_default().push(change);
    }
    Ok(changes)
}

/// Each publication's connection settings, from its stored connection document.
pub(crate) fn published_connections(
    rows: Vec<Row>,
) -> Result<BTreeMap<Uuid, ConnectionDetails>, ControlError> {
    rows.into_iter()
        .map(|row| {
            let details = serde_json::from_slice(&decompress(&row["body"])?)
                .map_err(|error| ControlError::Invalid(format!("connection document: {error}")))?;
            Ok((id_of(&row)?, details))
        })
        .collect()
}

/// Each connection with its jobs' own warehouses appended, from each publication's jobs document; none for an adapter without session warehouses.
pub(crate) fn job_warehouses(
    mut connections: BTreeMap<Uuid, ConnectionDetails>,
    (documents, bodies): (Vec<Row>, Vec<Row>),
) -> Result<BTreeMap<Uuid, ConnectionDetails>, ControlError> {
    let mut decoded: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for row in bodies {
        let hash: String = text_of(&row, "document_hash")?;
        let jobs: BTreeMap<String, JobDefinition> =
            serde_json::from_slice(&decompress(&row["body"])?)
                .map_err(|error| ControlError::Invalid(format!("jobs document: {error}")))?;
        let own: Vec<(String, String)> = jobs
            .into_iter()
            .filter_map(|(name, job)| {
                let warehouse = job
                    .settings
                    .get(JOB_WAREHOUSE_SETTING)?
                    .as_str()?
                    .to_owned();
                Some((name, warehouse))
            })
            .collect();
        decoded.insert(hash, own);
    }
    for row in documents {
        let Some(details) = connections.get_mut(&id_of(&row)?) else {
            continue;
        };
        let hash: String = text_of(&row, "document_hash")?;
        let own = decoded.get(&hash).ok_or_else(|| {
            ControlError::Invalid(format!("jobs document {hash} has no stored body"))
        })?;
        if details.warehouses.is_empty() {
            continue;
        }
        let rows: Vec<EffectiveWarehouse> = own
            .iter()
            .map(|(job, value)| {
                named_warehouse(value, (Some(job), WarehouseOrigin::Job), Some(details))
            })
            .collect();
        details.warehouses.extend(rows);
    }
    Ok(connections)
}

fn text_of(row: &Row, key: &str) -> Result<String, ControlError> {
    row[key]
        .as_str()
        .map(String::from)
        .ok_or_else(|| ControlError::Invalid(format!("stored {key} is not text")))
}

/// The publications, newest first, each with its changes and connection settings.
pub(crate) fn published_snapshots(
    rows: Vec<Row>,
    mut changes: BTreeMap<Uuid, Vec<PublishedChange>>,
    mut connections: BTreeMap<Uuid, ConnectionDetails>,
) -> Result<Vec<PublishedSnapshot>, ControlError> {
    rows.into_iter()
        .map(|row| {
            let mut snapshot = snapshot_of(row)?;
            snapshot.changes = changes.remove(&snapshot.snapshot_id).unwrap_or_default();
            snapshot.connection = connections.remove(&snapshot.snapshot_id);
            Ok(snapshot)
        })
        .collect()
}

fn snapshot_of(row: Row) -> Result<PublishedSnapshot, ControlError> {
    let snapshot_id = id_of(&row)?;
    let text = |key: &str| row[key].as_str().map(String::from);
    let published_at: DateTime<Utc> = serde_json::from_value(row["published_at"].clone())
        .map_err(|error| ControlError::Invalid(format!("stored publication time: {error}")))?;
    Ok(PublishedSnapshot {
        snapshot_id,
        generation: row["generation"].as_i64().unwrap_or_default(),
        git_revision: text("git_revision"),
        git_dirty: row["git_dirty"].as_i64() == Some(1),
        git_author: text("git_author"),
        environment_hash: text("environment_hash").unwrap_or_default(),
        sqb_version: text("sqb_version").unwrap_or_default(),
        published_at,
        changes: Vec::new(),
        connection: None,
    })
}

fn id_of(row: &Row) -> Result<Uuid, ControlError> {
    serde_json::from_value(row["snapshot_id"].clone())
        .map_err(|error| ControlError::Invalid(format!("stored snapshot id: {error}")))
}
