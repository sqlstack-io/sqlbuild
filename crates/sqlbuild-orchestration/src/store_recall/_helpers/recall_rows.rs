//! Sequence control-plane facts as Recall rows, insert them and identify retry conflicts within a control transaction.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, SecondsFormat};
use serde_json::{Map, Value, json};
use sqlbuild_core::identifier_text::main::quote_identifier::quote_identifier as sqlite_identifier;
use sqlbuild_recall::records::main::conflict_row::conflict_row;
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::models::{RecallRow, RecallValue, RowEnvelope};
use sqlbuild_recall::schema::constants::INGESTED_AT_COLUMN;
use sqlbuild_recall::schema::main::table_columns::table_columns;
use sqlbuild_recall::schema::main::table_spec::table_spec;
use sqlbuild_recall::schema::models::{ColumnSpec, ColumnType, Table};
use sqlbuild_recall::store::main::conflict_evidence::conflict_evidence;
use sqlbuild_recall::store::main::relational_insert::relational_insert;
use sqlbuild_recall::store::main::relational_lookup::relational_lookup;
use sqlbuild_recall::store::main::relational_row::relational_row;

use crate::releases::main::release_version::release_version;
use crate::store_recall::constants::WORKER_ROWS_PER_INSERT;
use crate::store_recall::main::append_recall::append_recall;
use crate::store_recall::models::RecallAppendOutcome;
use dagnet_server::events::models::ControlEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, NullKind, Parameter};
use dagnet_store::store::types::Row;

fn parameters(values: &[(&RecallValue, ColumnType)]) -> Result<Vec<Parameter>, ControlError> {
    values
        .iter()
        .map(|(value, kind)| {
            Ok(match (value, kind) {
                (RecallValue::Null, kind) => Parameter::Null(null_kind(*kind)),
                (RecallValue::Integer(value), ColumnType::Boolean) => {
                    Parameter::Boolean(*value != 0)
                }
                (RecallValue::Integer(value), _) => Parameter::Integer(*value),
                (RecallValue::Real(value), _) => Parameter::Real(*value),
                (RecallValue::Text(value), ColumnType::Json) => Parameter::Json(
                    serde_json::from_str(value)
                        .map_err(|error| ControlError::Invalid(error.to_string()))?,
                ),
                (RecallValue::Text(value), ColumnType::Timestamp) => Parameter::Time(
                    DateTime::parse_from_rfc3339(value)
                        .map_err(|error| ControlError::Invalid(error.to_string()))?
                        .to_utc(),
                ),
                (RecallValue::Text(value), _) => Parameter::Text(value.clone()),
                (RecallValue::Blob(value), _) => Parameter::Bytes(value.clone()),
            })
        })
        .collect()
}

pub(crate) fn text<'a>(row: &'a RecallRow, name: &str) -> Result<&'a str, ControlError> {
    match row.value(name) {
        Some(RecallValue::Text(value)) => Ok(value),
        _ => Err(ControlError::Invalid(format!("Recall {name} must be text"))),
    }
}

/// Insert new Recall events in one statement, omitting columns that default to NULL and are NULL throughout. Return storage IDs by event ID for new events only.
pub(crate) async fn write_events(
    transaction: ControlTransaction,
    rows: &[RecallRow],
) -> Result<(ControlTransaction, BTreeMap<String, i64>), ControlError> {
    let postgres = transaction.is_postgres();
    let stored: Vec<Cow<'_, RecallRow>> = rows.iter().map(relational_row).collect();
    if stored.is_empty() {
        return Ok((transaction, BTreeMap::new()));
    }
    let populated: BTreeSet<&str> = stored
        .iter()
        .flat_map(|row| &row.values)
        .filter_map(|(name, value)| (!matches!(value, RecallValue::Null)).then_some(*name))
        .collect();
    let columns: Vec<(&str, ColumnType)> = table_columns(Table::Events)
        .into_iter()
        .filter(|column| column.name != INGESTED_AT_COLUMN)
        .filter(|column| !column.nullable || populated.contains(column.name))
        .map(|column| (column.name, column.column_type))
        .collect();
    let elements: Vec<Value> = stored
        .iter()
        .map(|row| elements_of(row, &columns, postgres))
        .collect::<Result<_, _>>()?;
    let names: Vec<String> = columns
        .iter()
        .map(|(name, _)| sqlite_identifier(name))
        .chain(std::iter::once(INGESTED_AT_COLUMN.to_owned()))
        .collect();
    let (values, source) = if postgres {
        (
            columns
                .iter()
                .enumerate()
                .map(|(index, (_, kind))| {
                    format!("CAST(j.value->>{index} AS {})", kind.postgres_type())
                })
                .chain(std::iter::once("CAST($2 AS TIMESTAMPTZ)".to_owned()))
                .collect::<Vec<_>>(),
            "jsonb_array_elements(CAST($1 AS JSONB)) WITH ORDINALITY AS j(value, position) ORDER BY j.position",
        )
    } else {
        (
            (0..columns.len())
                .map(|index| format!("json_extract(j.value, '$[{index}]')"))
                .chain(std::iter::once("$2".to_owned()))
                .collect::<Vec<_>>(),
            "json_each($1) AS j WHERE true ORDER BY j.key",
        )
    };
    let now = transaction.now;
    let (transaction, inserted) = query(
        transaction,
        &format!(
            "INSERT INTO {} ({}) SELECT {} FROM {source} ON CONFLICT DO NOTHING RETURNING storage_id, event_id",
            sqlite_identifier(table_spec(Table::Events).name),
            names.join(", "),
            values.join(", ")
        ),
        vec![Parameter::Json(Value::Array(elements)), Parameter::Time(now)],
    )
    .await?;
    let storage_ids: BTreeMap<String, i64> = inserted
        .iter()
        .filter_map(|row| {
            Some((
                row["event_id"].as_str()?.to_owned(),
                row["storage_id"].as_i64()?,
            ))
        })
        .collect();
    Ok((transaction, storage_ids))
}

/// Whether any of `rows` holds a value for `column`.
fn held_by_any(rows: &[Cow<'_, RecallRow>], column: &str) -> bool {
    rows.iter().any(|row| row.value(column).is_some())
}

/// One event's values for `columns`, in order, as `write_events` passes them.
fn elements_of(
    row: &RecallRow,
    columns: &[(&str, ColumnType)],
    postgres: bool,
) -> Result<Value, ControlError> {
    columns
        .iter()
        .map(|(name, kind)| element(row.value(name), *kind, postgres))
        .collect()
}

/// One event value as `write_events` passes it, holding what `write_row` binds: JSON as its text, and on SQLite a time as the text it stores.
fn element(
    value: Option<&RecallValue>,
    kind: ColumnType,
    postgres: bool,
) -> Result<Value, ControlError> {
    let Some(value) = value else {
        return Ok(Value::Null);
    };
    if let (RecallValue::Text(text), ColumnType::Json) = (value, kind) {
        return Ok(Value::String(text.clone()));
    }
    Ok(match (parameters(&[(value, kind)])?.remove(0), postgres) {
        (Parameter::Null(_), _) => Value::Null,
        (Parameter::Integer(number), _) => Value::from(number),
        (Parameter::Real(number), _) => Value::from(number),
        (Parameter::Boolean(flag), true) => Value::from(flag),
        (Parameter::Boolean(flag), false) => Value::from(i64::from(flag)),
        (Parameter::Time(time), _) => {
            Value::String(time.to_rfc3339_opts(SecondsFormat::Micros, true))
        }
        (Parameter::Text(text), _) => Value::String(text),
        _ => {
            return Err(ControlError::Invalid(
                "a batched Recall event holds only text, numbers, JSON and times".into(),
            ));
        }
    })
}

pub(crate) async fn write_row(
    transaction: ControlTransaction,
    row: &RecallRow,
) -> Result<(ControlTransaction, RecallAppendOutcome), ControlError> {
    let postgres = transaction.is_postgres();
    let ingested = RecallValue::Text(transaction.now.to_rfc3339_opts(SecondsFormat::Micros, true));
    let columns: HashSet<String> = table_columns(row.table)
        .into_iter()
        .map(|column| column.name.to_owned())
        .collect();
    let stored = relational_row(row);
    let insert = relational_insert((&stored, &columns), &ingested, postgres);
    let returning = if row.table == Table::Events {
        "storage_id"
    } else {
        "1 AS inserted"
    };
    let (transaction, rows) = query(
        transaction,
        &format!("{} RETURNING {returning}", insert.sql),
        parameters(&insert.values)?,
    )
    .await?;
    if let Some(found) = rows.first() {
        return Ok((
            transaction,
            RecallAppendOutcome {
                inserted: true,
                storage_id: found.get("storage_id").and_then(serde_json::Value::as_i64),
                conflict: None,
            },
        ));
    }
    let lookup = relational_lookup(row, postgres, true);
    let (transaction, rows) = query(transaction, &lookup.sql, parameters(&lookup.values)?).await?;
    let found = rows.first().ok_or_else(|| {
        ControlError::Invalid("Recall duplicate has no matching stored key".into())
    })?;
    let existing = found
        .get("content_hash")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| ControlError::Invalid("stored Recall row has no content hash".into()))?;
    Ok((
        transaction,
        RecallAppendOutcome {
            inserted: false,
            storage_id: found.get("storage_id").and_then(serde_json::Value::as_i64),
            conflict: conflict_evidence(row, existing),
        },
    ))
}

/// The invocation's next sequence number and when it started, if it has events.
pub(crate) async fn next_sequence(
    transaction: ControlTransaction,
    invocation_id: &str,
) -> Result<(ControlTransaction, i64, Option<String>), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT invocation_sequence AS last_sequence, invocation_started_at AS started_at FROM recall_events \
         WHERE invocation_id=$1 ORDER BY invocation_sequence DESC LIMIT 1",
        vec![Parameter::Text(invocation_id.to_owned())]).await?;
    let previous = rows.first();
    let sequence = previous
        .and_then(|row| row.get("last_sequence"))
        .and_then(Value::as_i64)
        .map_or(Some(0), |value| value.checked_add(1))
        .ok_or_else(|| ControlError::Invalid("run event sequence is exhausted".into()))?;
    let started_at = previous
        .and_then(|row| row.get("started_at"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok((transaction, sequence, started_at))
}

/// Each of `invocation_ids`' next sequence number and when it started, as `next_sequence` reads one, in one statement; an invocation without events is absent.
pub(crate) async fn next_sequences(
    transaction: ControlTransaction,
    invocation_ids: &BTreeSet<String>,
) -> Result<(ControlTransaction, BTreeMap<String, (i64, Option<String>)>), ControlError> {
    let sql = if transaction.is_postgres() {
        "SELECT ids.value AS invocation_id, latest.last_sequence, latest.started_at \
         FROM jsonb_array_elements_text(CAST($1 AS JSONB)) ids CROSS JOIN LATERAL (\
             SELECT invocation_sequence AS last_sequence, invocation_started_at AS started_at \
             FROM recall_events WHERE invocation_id=ids.value AND invocation_sequence IS NOT NULL \
             ORDER BY invocation_sequence DESC LIMIT 1) latest"
    } else {
        "SELECT e.invocation_id, e.invocation_sequence AS last_sequence, e.invocation_started_at AS started_at \
         FROM json_each($1) ids CROSS JOIN recall_events e WHERE e.storage_id=(\
             SELECT storage_id FROM recall_events WHERE invocation_id=ids.value AND invocation_sequence IS NOT NULL \
             ORDER BY invocation_sequence DESC LIMIT 1)"
    };
    let (transaction, rows) = query(
        transaction,
        sql,
        vec![Parameter::Json(json!(invocation_ids))],
    )
    .await?;
    let mut next: BTreeMap<String, (i64, Option<String>)> = BTreeMap::new();
    for row in rows {
        let (Some(invocation_id), Some(last)) = (
            row.get("invocation_id").and_then(Value::as_str),
            row.get("last_sequence").and_then(Value::as_i64),
        ) else {
            return Err(ControlError::Invalid(
                "stored event has no invocation sequence".into(),
            ));
        };
        let sequence = last
            .checked_add(1)
            .ok_or_else(|| ControlError::Invalid("run event sequence is exhausted".into()))?;
        let started_at = row
            .get("started_at")
            .and_then(Value::as_str)
            .map(str::to_owned);
        next.insert(invocation_id.to_owned(), (sequence, started_at));
    }
    Ok((transaction, next))
}

/// `event` as the Recall row stored at `sequence` of an invocation that started at `started_at`, or at the event when it is the first.
pub(crate) fn event_row(
    event: ControlEvent<'_>,
    (sequence, started_at): (i64, Option<&str>),
) -> Result<RecallRow, ControlError> {
    let timestamp = event
        .occurred_at
        .to_rfc3339_opts(SecondsFormat::Micros, true);
    let envelope = RowEnvelope {
        invocation_id: event.invocation_id,
        invocation_started_at: started_at.unwrap_or(&timestamp).into(),
        producer_version: release_version().unwrap_or("unknown").into(),
    };
    let object = Map::from_iter([
        ("event_id".into(), json!(event.event_id)),
        ("event_type".into(), json!(event.event_type)),
        ("schema_version".into(), json!(1)),
        ("occurred_at".into(), json!(timestamp)),
        ("producer".into(), json!(event.producer)),
        ("invocation_sequence".into(), json!(sequence)),
        ("run_id".into(), json!(event.run_id)),
        ("payload".into(), event.payload),
    ]);
    event_object_row(&envelope, &object).map_err(|error| ControlError::Invalid(error.to_string()))
}

/// Append many new events of one invocation, as `append_control_events` describes.
pub(crate) async fn append_events(
    transaction: ControlTransaction,
    (invocation_id, events): (&str, Vec<ControlEvent<'_>>),
) -> Result<(ControlTransaction, Vec<i64>), ControlError> {
    if events.is_empty() {
        return Ok((transaction, Vec::new()));
    }
    let (transaction, first, started_at) = next_sequence(transaction, invocation_id).await?;
    let mut event_ids: Vec<String> = Vec::with_capacity(events.len());
    let mut rows = Vec::with_capacity(events.len());
    for (sequence, event) in (first..).zip(events) {
        event_ids.push(event.event_id.to_string());
        rows.push(event_row(event, (sequence, started_at.as_deref()))?);
    }
    let (transaction, stored) = write_events(transaction, &rows).await?;
    let storage_ids: Vec<i64> = event_ids
        .iter()
        .map(|event_id| {
            stored.get(event_id).copied().ok_or_else(|| {
                ControlError::Invalid("run event conflicts with a durable fact".into())
            })
        })
        .collect::<Result<_, _>>()?;
    Ok((transaction, storage_ids))
}

/// The store's NULL binding for a Recall column of type `kind`.
fn null_kind(kind: ColumnType) -> NullKind {
    match kind {
        ColumnType::Text => NullKind::Text,
        ColumnType::Integer => NullKind::Integer,
        ColumnType::Real => NullKind::Real,
        ColumnType::Blob => NullKind::Blob,
        ColumnType::Timestamp => NullKind::Timestamp,
        ColumnType::Json => NullKind::Json,
        ColumnType::Boolean => NullKind::Boolean,
    }
}

/// `events` of any number of invocations in statements that do not grow with their number, as `append_control_event` appends each in turn: each invocation's events follow its last stored one, in the order given. Each event's outcome, in order; an event the store already holds goes through `append_recall`, as it would alone.
pub(crate) async fn append_invocations_events(
    transaction: ControlTransaction,
    events: Vec<ControlEvent<'_>>,
) -> Result<(ControlTransaction, Vec<RecallAppendOutcome>), ControlError> {
    let invocations: BTreeSet<String> = events
        .iter()
        .map(|event| event.invocation_id.clone())
        .collect();
    let (transaction, next) = next_sequences(transaction, &invocations).await?;
    let (event_ids, rows) = sequenced_rows(next, events)?;
    let (mut transaction, stored) = write_events(transaction, &rows).await?;
    let mut outcomes: Vec<RecallAppendOutcome> = Vec::with_capacity(rows.len());
    for (event_id, row) in event_ids.iter().zip(&rows) {
        let outcome = match stored.get(event_id) {
            Some(&storage_id) => RecallAppendOutcome {
                inserted: true,
                storage_id: Some(storage_id),
                conflict: None,
            },
            None => {
                let outcome;
                (transaction, outcome) = append_recall(transaction, row).await?;
                outcome
            }
        };
        outcomes.push(outcome);
    }
    Ok((transaction, outcomes))
}

/// Each event's ID and its Recall row, numbered after its invocation's last stored event in `next`, or from 0 for a new invocation, which then starts at its first event.
fn sequenced_rows(
    mut next: BTreeMap<String, (i64, Option<String>)>,
    events: Vec<ControlEvent<'_>>,
) -> Result<(Vec<String>, Vec<RecallRow>), ControlError> {
    let mut event_ids: Vec<String> = Vec::with_capacity(events.len());
    let mut rows: Vec<RecallRow> = Vec::with_capacity(events.len());
    for event in events {
        let invocation_id = event.invocation_id.clone();
        let (sequence, started_at) = next.remove(&invocation_id).unwrap_or((0, None));
        event_ids.push(event.event_id.to_string());
        let row = event_row(event, (sequence, started_at.as_deref()))?;
        let following = sequence
            .checked_add(1)
            .ok_or_else(|| ControlError::Invalid("run event sequence is exhausted".into()))?;
        let started_at = text(&row, "invocation_started_at")?.to_owned();
        next.insert(invocation_id, (following, Some(started_at)));
        rows.push(row);
    }
    Ok((event_ids, rows))
}

/// The caller holds the control writer. Resolve keys in database types so two spellings of a timestamp still identify one row.
pub(crate) async fn append_worker_records(
    mut transaction: ControlTransaction,
    envelope: &RowEnvelope,
    rows: &[RecallRow],
) -> Result<(ControlTransaction, Vec<RecallAppendOutcome>), ControlError> {
    let mut tables: BTreeMap<Table, Vec<usize>> = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        tables.entry(row.table).or_default().push(index);
    }
    let batched =
        transaction.is_postgres() && !rows.is_empty() && rows.len() <= WORKER_ROWS_PER_INSERT;
    let mut matches_by_position: BTreeMap<usize, Row> = BTreeMap::new();
    if batched {
        let matches;
        (transaction, matches) = insert_and_lookup(transaction, rows, &tables).await?;
        for found in matches {
            let index = serde_json::from_value::<usize>(found["idx"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            matches_by_position.insert(index, found);
        }
    }
    let mut outcomes: BTreeMap<usize, RecallAppendOutcome> = BTreeMap::new();
    for (table, positions) in tables {
        let matches;
        if batched {
            matches = positions
                .iter()
                .map(|index| {
                    matches_by_position
                        .remove(index)
                        .ok_or_else(|| ControlError::Schema("missing Recall batch position".into()))
                })
                .collect::<Result<Vec<_>, _>>()?;
        } else {
            (transaction, matches) = lookup(transaction, table, (rows, &positions)).await?;
        }
        let mut fresh: Vec<&RecallRow> = Vec::new();
        for (position, found) in positions.into_iter().zip(matches) {
            let first = serde_json::from_value::<usize>(found["first_idx"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            let existing = found["content_hash"].as_str();
            let inserted = existing.is_none() && position == first;
            if inserted && !batched {
                fresh.push(&rows[position]);
            }
            let conflict = existing
                .or_else(|| rows[first].content_hash())
                .and_then(|hash| conflict_evidence(&rows[position], hash));
            outcomes.insert(
                position,
                RecallAppendOutcome {
                    inserted,
                    storage_id: None,
                    conflict,
                },
            );
        }
        transaction = insert_rows(transaction, table, &fresh).await?;
    }
    let detected = transaction.now.to_rfc3339_opts(SecondsFormat::Micros, true);
    let conflicts: Vec<_> = outcomes
        .values()
        .filter_map(|outcome| outcome.conflict.as_ref())
        .map(|evidence| {
            conflict_row(
                envelope,
                (table_spec(evidence.table).name, &evidence.record_key),
                (&evidence.existing_sha256, &evidence.rejected_sha256),
                &detected,
            )
        })
        .collect();
    let evidence: Vec<_> = conflicts.iter().collect();
    transaction = insert_rows(transaction, Table::Conflicts, &evidence).await?;
    Ok((transaction, outcomes.into_values().collect()))
}

/// PostgreSQL returns pre-insert key matches while inserting only the first new row for each key.
async fn insert_and_lookup(
    transaction: ControlTransaction,
    rows: &[RecallRow],
    tables: &BTreeMap<Table, Vec<usize>>,
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let mut bindings = vec![Parameter::Time(transaction.now)];
    let mut parts: Vec<String> = Vec::new();
    let mut results: Vec<String> = Vec::new();
    for (n, (&table, positions)) in tables.iter().enumerate() {
        let spec = table_spec(table);
        let stored: Vec<_> = positions
            .iter()
            .map(|&i| relational_row(&rows[i]))
            .collect();
        let columns: Vec<_> = table_columns(table)
            .into_iter()
            .filter(|column| column.name != INGESTED_AT_COLUMN && held_by_any(&stored, column.name))
            .collect();
        let names = column_names(&columns);
        let keys = spec
            .key
            .iter()
            .map(|name| sqlite_identifier(name))
            .collect::<Vec<_>>()
            .join(",");
        let mut values: Vec<String> = Vec::new();
        for (position, row) in positions.iter().zip(stored) {
            let fields;
            (bindings, fields) = bind(&row, &columns, bindings)?;
            values.push(format!("({position}, {fields})"));
        }
        let target = spec.name;
        let values = values.join(",");
        parts.push(format!("incoming{n}(idx, {names}) AS (VALUES {values}), \
            matched{n} AS (SELECT i.*, min(i.idx) OVER (PARTITION BY {keys}) AS first_idx, s.content_hash AS prior_hash \
            FROM incoming{n} i LEFT JOIN {target} s USING ({keys})), \
            added{n} AS (INSERT INTO {target} ({names}, {INGESTED_AT_COLUMN}) \
            SELECT {names}, $1 FROM matched{n} WHERE idx=first_idx AND prior_hash IS NULL ORDER BY idx)"));
        results.push(format!(
            "SELECT idx, first_idx, prior_hash AS content_hash FROM matched{n}"
        ));
    }
    query(
        transaction,
        &format!("WITH {} {}", parts.join(","), results.join(" UNION ALL ")),
        bindings,
    )
    .await
}

async fn lookup(
    transaction: ControlTransaction,
    table: Table,
    (rows, positions): (&[RecallRow], &[usize]),
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let spec = table_spec(table);
    let keys: Vec<_> = table_columns(table)
        .into_iter()
        .filter(|column| spec.key.contains(&column.name))
        .collect();
    let names = column_names(&keys);
    let mut bindings: Vec<Parameter> = Vec::new();
    let mut values: Vec<String> = Vec::new();
    for &position in positions {
        let key;
        (bindings, key) = bind(&rows[position], &keys, bindings)?;
        values.push(format!("({position}, {key})"));
    }
    query(
        transaction,
        &format!(
            "WITH incoming(idx, {names}) AS (VALUES {}) \
         SELECT idx, min(idx) OVER (PARTITION BY {names}) AS first_idx, stored.content_hash \
         FROM incoming LEFT JOIN {} stored USING ({names}) ORDER BY idx",
            values.join(","),
            spec.name
        ),
        bindings,
    )
    .await
}

fn column_names(columns: &[ColumnSpec]) -> String {
    columns
        .iter()
        .map(|column| sqlite_identifier(column.name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn bind(
    row: &RecallRow,
    columns: &[ColumnSpec],
    mut bindings: Vec<Parameter>,
) -> Result<(Vec<Parameter>, String), ControlError> {
    let start = bindings.len() + 1;
    let values: Vec<_> = columns
        .iter()
        .map(|column| {
            (
                row.value(column.name).unwrap_or(&RecallValue::Null),
                column.column_type,
            )
        })
        .collect();
    bindings.extend(parameters(&values)?);
    let fields = (start..=bindings.len())
        .map(|index| format!("${index}"))
        .collect::<Vec<_>>()
        .join(",");
    Ok((bindings, fields))
}

async fn insert_rows(
    mut transaction: ControlTransaction,
    table: Table,
    rows: &[&RecallRow],
) -> Result<ControlTransaction, ControlError> {
    for chunk in rows.chunks(WORKER_ROWS_PER_INSERT) {
        transaction = insert_chunk(transaction, table, chunk).await?;
    }
    Ok(transaction)
}

async fn insert_chunk(
    transaction: ControlTransaction,
    table: Table,
    rows: &[&RecallRow],
) -> Result<ControlTransaction, ControlError> {
    let stored: Vec<_> = rows.iter().map(|row| relational_row(row)).collect();
    let columns: Vec<_> = table_columns(table)
        .into_iter()
        .filter(|column| column.name != INGESTED_AT_COLUMN)
        .filter(|column| held_by_any(&stored, column.name))
        .collect();
    let mut bindings = vec![Parameter::Time(transaction.now)];
    let mut values: Vec<String> = Vec::new();
    for row in &stored {
        let fields;
        (bindings, fields) = bind(row, &columns, bindings)?;
        values.push(format!("({fields}, $1)"));
    }
    let conflict = if table == Table::Conflicts {
        " ON CONFLICT DO NOTHING"
    } else {
        ""
    };
    let (transaction, _) = query(
        transaction,
        &format!(
            "INSERT INTO {} ({}, {INGESTED_AT_COLUMN}) VALUES {}{conflict}",
            table_spec(table).name,
            column_names(&columns),
            values.join(",")
        ),
        bindings,
    )
    .await?;
    Ok(transaction)
}
