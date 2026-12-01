//! One page of a finished run's worker invocation as stored rows, for its location to copy into the target's Recall store.

use std::collections::BTreeMap;

use serde_json::Value;
use sqlbuild_recall::records::models::RecallValue;
use sqlbuild_recall::schema::main::table_spec::table_spec;
use sqlbuild_recall::schema::models::{ColumnType, Table};
use sqlbuild_recall::store::main::restore_relational_values::restore_relational_values;
use uuid::Uuid;

use crate::runs::constants::{
    RECALL_DELIVERY_PAGE_BYTES, RECALL_DELIVERY_PAGE_ROWS, RECALL_DELIVERY_TABLES,
};
use crate::runs::models::{RecallDeliveryCursor, RecallDeliveryPage, RecallRecord};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use crate::store::types::Row;

/// `None` when the invocation is not a finished run's of this location target, or none of its rows remain. Rows are ordered by each table's key, so a page read again holds the same rows.
pub async fn recall_delivery_page(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    (invocation_id, after): (&str, Option<RecallDeliveryCursor>),
) -> Result<Option<RecallDeliveryPage>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (mut transaction, owned) = owned(transaction, (location_id, target), invocation_id).await?;
    if !owned {
        commit(transaction).await?;
        return Ok(None);
    }
    let start: RecallDeliveryCursor = after.unwrap_or(RecallDeliveryCursor {
        table: RECALL_DELIVERY_TABLES[0],
        offset: 0,
    });
    let Some(first) = RECALL_DELIVERY_TABLES
        .iter()
        .position(|table| *table == start.table)
    else {
        return Err(ControlError::Invalid(
            "a Recall delivery page starts at a delivered table".into(),
        ));
    };
    let postgres: bool = transaction.is_postgres();
    let mut records: Vec<RecallRecord> = Vec::new();
    let mut producer_version: Option<String> = None;
    let mut bytes: usize = 0;
    let mut next: Option<RecallDeliveryCursor> = None;
    for (index, table) in RECALL_DELIVERY_TABLES.iter().enumerate().skip(first) {
        let mut offset: u64 = if index == first { start.offset } else { 0 };
        let room: usize = RECALL_DELIVERY_PAGE_ROWS - records.len();
        let rows;
        (transaction, rows) =
            table_rows(transaction, (*table, invocation_id), (offset, room)).await?;
        let full: bool = rows.len() == room;
        for row in rows {
            if bytes >= RECALL_DELIVERY_PAGE_BYTES && !records.is_empty() {
                next = Some(RecallDeliveryCursor {
                    table: *table,
                    offset,
                });
                break;
            }
            if producer_version.is_none() {
                producer_version = row["producer_version"].as_str().map(str::to_owned);
            }
            let (record, size) = record((*table, postgres), &row)?;
            bytes += size;
            records.push(record);
            offset += 1;
        }
        if next.is_some() {
            break;
        }
        if full {
            next = Some(RecallDeliveryCursor {
                table: *table,
                offset,
            });
            break;
        }
    }
    commit(transaction).await?;
    if records.is_empty() && after.is_none() {
        return Ok(None);
    }
    Ok(Some(RecallDeliveryPage {
        producer_version: producer_version.unwrap_or_default(),
        records,
        next,
    }))
}

/// Whether `invocation_id` is under the `worker/<claim>` namespace of a finished run of this location target; the scheduler's `run_claimed` event, whose ID is the claim, links the two.
async fn owned(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    invocation_id: &str,
) -> Result<(ControlTransaction, bool), ControlError> {
    let Some(claim) = invocation_id
        .strip_prefix("worker/")
        .map(|rest| rest.split('/').next().unwrap_or_default())
        .filter(|claim| Uuid::parse_str(claim).is_ok())
    else {
        return Ok((transaction, false));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT 1 AS owned FROM recall_events e JOIN sqb_runs r ON CAST(r.run_id AS TEXT)=e.run_id \
         WHERE e.event_type='run_claimed' AND e.producer='scheduler' AND e.event_id=$1 \
         AND r.location_id=$2 AND r.target=$3 AND r.ended_at IS NOT NULL LIMIT 1",
        vec![
            Parameter::Text(claim.to_owned()),
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
        ],
    )
    .await?;
    Ok((transaction, !rows.is_empty()))
}

/// Up to `limit` of the invocation's rows of `table` after `offset`; an artifact is the invocation's when one of its references names it, whichever invocation stored it first.
async fn table_rows(
    transaction: ControlTransaction,
    (table, invocation_id): (Table, &str),
    (offset, limit): (u64, usize),
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let spec = table_spec(table);
    let filter: String = if table == Table::Artifacts {
        format!(
            "digest IN (SELECT digest FROM {} WHERE invocation_id=$1)",
            table_spec(Table::ArtifactRefs).name
        )
    } else {
        "invocation_id=$1".to_owned()
    };
    query(
        transaction,
        &format!(
            "SELECT * FROM {} WHERE {filter} ORDER BY {} LIMIT $2 OFFSET $3",
            spec.name,
            spec.key.join(", ")
        ),
        vec![
            Parameter::Text(invocation_id.to_owned()),
            Parameter::Integer(limit as i64),
            Parameter::Integer(offset as i64),
        ],
    )
    .await
}

/// The row's own columns as a transported record, which the receiver gives its envelope and digest, and the bytes of its text and content. SQLite control stores keep JSON as its text; PostgreSQL returns it parsed.
fn record(
    (table, postgres): (Table, bool),
    row: &Row,
) -> Result<(RecallRecord, usize), ControlError> {
    let mut values: BTreeMap<String, RecallValue> = BTreeMap::new();
    let mut size: usize = 0;
    for column in table_spec(table).columns {
        let stored: &Value = row.get(column.name).unwrap_or(&Value::Null);
        let value: RecallValue = match (stored, column.column_type) {
            (Value::Null, _) => RecallValue::Null,
            (Value::Bool(flag), _) => RecallValue::Integer(i64::from(*flag)),
            (Value::Number(number), ColumnType::Real) => {
                RecallValue::Real(number.as_f64().unwrap_or_default())
            }
            (Value::Number(number), ColumnType::Integer | ColumnType::Boolean) => {
                RecallValue::Integer(number.as_i64().unwrap_or_default())
            }
            (Value::String(text), ColumnType::Text | ColumnType::Timestamp) => {
                RecallValue::Text(text.clone())
            }
            (Value::String(text), ColumnType::Json) if !postgres => RecallValue::Text(text.clone()),
            (Value::Array(bytes), ColumnType::Blob) => RecallValue::Blob(
                bytes
                    .iter()
                    .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
                    .collect::<Option<Vec<u8>>>()
                    .ok_or_else(|| ControlError::Schema("stored Recall bytes".into()))?,
            ),
            (json, ColumnType::Json) => RecallValue::Text(json.to_string()),
            _ => {
                return Err(ControlError::Schema(format!(
                    "stored Recall column {} has an unexpected type",
                    column.name
                )));
            }
        };
        size += match &value {
            RecallValue::Text(text) => text.len(),
            RecallValue::Blob(bytes) => bytes.len(),
            _ => 0,
        };
        values.insert(column.name.to_owned(), value);
    }
    restore_relational_values(table, &mut values);
    Ok((RecallRecord { table, values }, size))
}
