//! A target's publication connection settings as a person browses them, from their stored documents.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::declarations::types::JobDefinition;
use crate::snapshots::constants::JOB_WAREHOUSE_SETTING;
use crate::snapshots::main::reads::named_warehouse::named_warehouse;
use crate::snapshots::models::{ConnectionDetails, EffectiveWarehouse, WarehouseOrigin};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decompress::decompress;
use dagnet_store::store::types::Row;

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

fn id_of(row: &Row) -> Result<Uuid, ControlError> {
    serde_json::from_value(row["snapshot_id"].clone())
        .map_err(|error| ControlError::Invalid(format!("stored snapshot id: {error}")))
}
