//! A finished run's worker invocation, or the scheduler's decisions about it, read as transported Recall records, one bounded page at a time.

use std::collections::BTreeMap;
use std::time::SystemTime;

use serde_json::Value;
use sqlbuild_recall::records::constants::ORCHESTRATED_ORIGIN;
use sqlbuild_recall::records::constants::SCHEDULER_INVOCATION_PREFIX;
use sqlbuild_recall::records::main::format_timestamp::format_timestamp;
use sqlbuild_recall::records::models::RecallValue;
use sqlbuild_recall::schema::main::restore_relational_values::restore_relational_values;
use sqlbuild_recall::schema::main::table_spec::table_spec;
use sqlbuild_recall::schema::models::{ColumnSpec, ColumnType, Table};
use sqlbuild_recall::writer::models::DeliveryStream;
use uuid::Uuid;

use crate::releases::main::release_version::release_version;
use crate::run_output::models::{RecallDeliveryCursor, RecallRecord};
use crate::runs::_helpers::recall_delivery::ending::reported_ending;
use crate::runs::constants::{
    RECALL_DELIVERY_PAGE_BYTES, RECALL_DELIVERY_PAGE_ROWS, RECALL_DELIVERY_TABLES,
};
use dagnet_server::runs::main::recall_delivery::delivered_scheduler_events::delivered_scheduler_events;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// What one page read: its records, the producer version of the invocation's own rows, and where the next page starts.
pub(in crate::runs) struct ReadPage {
    pub(in crate::runs) records: Vec<RecallRecord>,
    pub(in crate::runs) producer_version: Option<String>,
    pub(in crate::runs) next: Option<RecallDeliveryCursor>,
}

/// Whether `invocation_id` is a finished run's of this location target: under its `worker/<claim>` namespace, which the scheduler's `run_claimed` event, whose ID is the claim, links to the run, or its `scheduler/<run>`.
pub(in crate::runs) async fn owned(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    invocation_id: &str,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (sql, id): (&str, Parameter) = match invocation_id.strip_prefix(SCHEDULER_INVOCATION_PREFIX)
    {
        Some(run_id) => match Uuid::parse_str(run_id) {
            Ok(parsed) if parsed.to_string() == run_id => (
                "SELECT 1 AS owned FROM {prefix}runs r WHERE r.run_id=$1 \
                 AND r.location_id=$2 AND r.target=$3 AND r.ended_at IS NOT NULL LIMIT 1",
                Parameter::Id(parsed),
            ),
            _ => return Ok((transaction, false)),
        },
        None => {
            let claim: &str = invocation_id
                .strip_prefix("worker/")
                .and_then(|rest| rest.split('/').next())
                .unwrap_or_default();
            if Uuid::parse_str(claim).is_err() {
                return Ok((transaction, false));
            }
            (
                "SELECT 1 AS owned FROM recall_events e JOIN {prefix}runs r ON CAST(r.run_id AS TEXT)=e.run_id \
                 WHERE e.event_type='run_claimed' AND e.producer='scheduler' AND e.event_id=$1 \
                 AND r.location_id=$2 AND r.target=$3 AND r.ended_at IS NOT NULL LIMIT 1",
                Parameter::Text(claim.to_owned()),
            )
        }
    };
    let (transaction, rows) = query(
        transaction,
        sql,
        vec![
            id,
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
        ],
    )
    .await?;
    Ok((transaction, !rows.is_empty()))
}

/// Read from `start` through the delivered tables in order until the page is full by rows or bytes; rows are ordered by each table's key, so a page read again holds the same rows.
pub(in crate::runs) async fn read_page(
    mut transaction: ControlTransaction,
    invocation_id: &str,
    start: RecallDeliveryCursor,
) -> Result<(ControlTransaction, ReadPage), ControlError> {
    let first: usize = RECALL_DELIVERY_TABLES
        .iter()
        .position(|table| *table == start.table)
        .ok_or_else(|| {
            ControlError::Invalid("a Recall delivery page starts at a delivered table".into())
        })?;
    let postgres: bool = transaction.is_postgres();
    let mut page = ReadPage {
        records: Vec::new(),
        producer_version: None,
        next: None,
    };
    let mut bytes: usize = 0;
    for (index, table) in RECALL_DELIVERY_TABLES.iter().enumerate().skip(first) {
        let offset: u64 = if index == first { start.offset } else { 0 };
        let room: usize = RECALL_DELIVERY_PAGE_ROWS - page.records.len();
        let rows;
        (transaction, rows) =
            table_rows(transaction, (*table, invocation_id), (offset, room)).await?;
        let full: bool = rows.len() == room;
        let taken: u64;
        (page, bytes, taken) = take_rows(page, (*table, postgres, offset), &rows, bytes)?;
        if page.next.is_some() {
            break;
        }
        if full {
            page.next = Some(RecallDeliveryCursor {
                table: *table,
                offset: offset + taken,
            });
            break;
        }
    }
    if page.producer_version.is_none() && !page.records.is_empty() {
        (transaction, page.producer_version) = own_version(transaction, invocation_id).await?;
    }
    Ok((transaction, page))
}

/// The producer version of the invocation's artifact references, for a page that holds only artifacts, which other invocations may have stored first.
async fn own_version(
    transaction: ControlTransaction,
    invocation_id: &str,
) -> Result<(ControlTransaction, Option<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT producer_version FROM {} WHERE invocation_id=$1 LIMIT 1",
            table_spec(Table::ArtifactRefs).name
        ),
        vec![Parameter::Text(invocation_id.to_owned())],
    )
    .await?;
    Ok((
        transaction,
        rows.first()
            .and_then(|row| row["producer_version"].as_str())
            .map(str::to_owned),
    ))
}

/// Add rows read from `offset` to the page until it holds its bytes; the page, its bytes, and how many rows it took. A page that stops short gets its cursor at the first row it left.
fn take_rows(
    mut page: ReadPage,
    (table, postgres, offset): (Table, bool, u64),
    rows: &[Row],
    mut bytes: usize,
) -> Result<(ReadPage, usize, u64), ControlError> {
    let mut taken: u64 = 0;
    for row in rows {
        if bytes >= RECALL_DELIVERY_PAGE_BYTES && !page.records.is_empty() {
            page.next = Some(RecallDeliveryCursor {
                table,
                offset: offset + taken,
            });
            return Ok((page, bytes, taken));
        }
        if page.producer_version.is_none() && table != Table::Artifacts {
            page.producer_version = row["producer_version"].as_str().map(str::to_owned);
        }
        let (record, size) = record((table, postgres), row)?;
        bytes += size;
        page.records.push(record);
        taken += 1;
    }
    Ok((page, bytes, taken))
}

/// Up to `limit` of the invocation's rows of `table` after `offset`; an artifact is the invocation's when one of its references names it, whichever invocation stored it first. A worker invocation's reported ending follows its stored events, at the position their count gives it.
async fn table_rows(
    transaction: ControlTransaction,
    (table, invocation_id): (Table, &str),
    (offset, limit): (u64, usize),
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let spec = table_spec(table);
    let scheduler: bool = invocation_id.starts_with(SCHEDULER_INVOCATION_PREFIX);
    let filter: String = if scheduler {
        match table {
            Table::Events => format!(
                "invocation_id=$1 AND event_type IN ({})",
                delivered_scheduler_events()
            ),
            Table::Invocations => return Ok((transaction, scheduler_invocation(offset))),
            Table::Delivery => return Ok((transaction, scheduler_delivery(offset))),
            _ => return Ok((transaction, Vec::new())),
        }
    } else if table == Table::Artifacts {
        format!(
            "digest IN (SELECT digest FROM {} WHERE invocation_id=$1)",
            table_spec(Table::ArtifactRefs).name
        )
    } else {
        "invocation_id=$1".to_owned()
    };
    let (transaction, mut rows) = query(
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
    .await?;
    if scheduler || table != Table::Events || rows.len() >= limit {
        return Ok((transaction, rows));
    }
    let (transaction, stored) = match rows.is_empty() && offset > 0 {
        true => stored_events(transaction, invocation_id).await?,
        false => (transaction, offset + rows.len() as u64),
    };
    if offset > stored {
        return Ok((transaction, rows));
    }
    let postgres: bool = transaction.is_postgres();
    let (transaction, ending) = reported_ending(transaction, invocation_id, postgres).await?;
    rows.extend(ending);
    Ok((transaction, rows))
}

/// How many events `invocation_id` has stored.
async fn stored_events(
    transaction: ControlTransaction,
    invocation_id: &str,
) -> Result<(ControlTransaction, u64), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT COUNT(*) AS stored FROM {} WHERE invocation_id=$1",
            table_spec(Table::Events).name
        ),
        vec![Parameter::Text(invocation_id.to_owned())],
    )
    .await?;
    let stored: u64 = rows
        .first()
        .and_then(|row| row.get("stored"))
        .and_then(Value::as_u64)
        .unwrap_or_default();
    Ok((transaction, stored))
}

/// The invocations row of a `scheduler/<run>`, which the control store doesn't keep.
fn scheduler_invocation(offset: u64) -> Vec<Row> {
    if offset > 0 {
        return Vec::new();
    }
    vec![Row::from([
        ("command".to_owned(), Value::from("scheduler")),
        ("origin".to_owned(), Value::from(ORCHESTRATED_ORIGIN)),
        (
            "producer_version".to_owned(),
            Value::from(release_version().unwrap_or("unknown")),
        ),
    ])]
}

/// The delivery row of a `scheduler/<run>`, which the control store doesn't keep: the server writes its decisions whole, and a target store counts an invocation as delivered once it holds its header and a delivery row.
fn scheduler_delivery(offset: u64) -> Vec<Row> {
    if offset > 0 {
        return Vec::new();
    }
    let counts = [
        "accepted",
        "delivered",
        "filtered",
        "dropped",
        "failed",
        "conflicts",
    ]
    .map(|column| (column.to_owned(), Value::from(0)));
    vec![Row::from_iter(counts.into_iter().chain([
        (
            "stream".to_owned(),
            Value::from(DeliveryStream::Invocation.as_str()),
        ),
        ("flush_complete".to_owned(), Value::from(1)),
        (
            "written_at".to_owned(),
            Value::from(format_timestamp(SystemTime::now())),
        ),
        (
            "producer_version".to_owned(),
            Value::from(release_version().unwrap_or("unknown")),
        ),
    ]))]
}

/// The row's own columns as a transported record, which the receiver gives its envelope and digest, and the bytes of its text and content.
fn record(
    (table, postgres): (Table, bool),
    row: &Row,
) -> Result<(RecallRecord, usize), ControlError> {
    let mut values: BTreeMap<String, RecallValue> = BTreeMap::new();
    let mut size: usize = 0;
    for column in table_spec(table).columns {
        let value: RecallValue = column_value(column, row, postgres)?;
        size += match &value {
            RecallValue::Text(text) => text.len(),
            RecallValue::Blob(bytes) => bytes.len(),
            _ => 0,
        };
        values.insert(column.name.to_owned(), value);
    }
    let values = restore_relational_values(table, values);
    Ok((RecallRecord { table, values }, size))
}

/// One stored column as a Recall value. SQLite control stores keep JSON as its text; PostgreSQL returns it parsed.
fn column_value(
    column: &ColumnSpec,
    row: &Row,
    postgres: bool,
) -> Result<RecallValue, ControlError> {
    let stored: &Value = row.get(column.name).unwrap_or(&Value::Null);
    Ok(match (stored, column.column_type) {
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
        (Value::Array(bytes), ColumnType::Blob) => RecallValue::Blob(blob(bytes)?),
        (json, ColumnType::Json) => RecallValue::Text(json.to_string()),
        _ => {
            return Err(ControlError::Schema(format!(
                "stored Recall column {} has an unexpected type",
                column.name
            )));
        }
    })
}

/// A stored byte array; a value that is not a byte is a schema error.
fn blob(bytes: &[Value]) -> Result<Vec<u8>, ControlError> {
    let mut blob: Vec<u8> = Vec::with_capacity(bytes.len());
    for byte in bytes {
        match byte.as_u64().map(u8::try_from) {
            Some(Ok(byte)) => blob.push(byte),
            Some(Err(_)) | None => return Err(ControlError::Schema("stored Recall bytes".into())),
        }
    }
    Ok(blob)
}
