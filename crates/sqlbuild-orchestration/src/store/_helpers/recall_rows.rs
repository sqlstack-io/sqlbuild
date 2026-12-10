//! Insert native Recall rows and identify retry conflicts within a control transaction.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, SecondsFormat};
use serde_json::Value;
use sqlbuild_core::identifier_text::main::quote_identifier::quote_identifier as sqlite_identifier;
use sqlbuild_recall::records::models::{RecallRow, RecallValue};
use sqlbuild_recall::schema::constants::INGESTED_AT_COLUMN;
use sqlbuild_recall::schema::main::table_columns::table_columns;
use sqlbuild_recall::schema::main::table_spec::table_spec;
use sqlbuild_recall::schema::models::{ColumnType, Table};
use sqlbuild_recall::store::main::conflict_evidence::conflict_evidence;
use sqlbuild_recall::store::main::relational_insert::relational_insert;
use sqlbuild_recall::store::main::relational_lookup::relational_lookup;
use sqlbuild_recall::store::main::relational_row::relational_row;

use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{Connection, ControlTransaction, Parameter, RecallAppendOutcome};

fn parameters(values: &[(&RecallValue, ColumnType)]) -> Result<Vec<Parameter>, ControlError> {
    values
        .iter()
        .map(|(value, kind)| {
            Ok(match (value, kind) {
                (RecallValue::Null, kind) => Parameter::Null(*kind),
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

/// Insert new Recall events in one statement however many there are, as `write_row` stores each, and return each one's storage ID by event ID. An event the store already holds is left out of the answer.
pub(crate) async fn write_events(
    transaction: ControlTransaction,
    rows: &[RecallRow],
) -> Result<(ControlTransaction, BTreeMap<String, i64>), ControlError> {
    let postgres = matches!(transaction.connection, Some(Connection::Postgres(_)));
    let stored: Vec<Cow<'_, RecallRow>> = rows.iter().map(relational_row).collect();
    if stored.is_empty() {
        return Ok((transaction, BTreeMap::new()));
    }
    let columns: Vec<(&str, ColumnType)> = table_columns(Table::Events)
        .into_iter()
        .filter(|column| column.name != INGESTED_AT_COLUMN)
        .filter(|column| held_by_any(&stored, column.name))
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
    Ok(match (parameters(&[(value, kind)])?.remove(0), postgres) {
        (Parameter::Null(_), _) => Value::Null,
        (Parameter::Integer(number), _) => Value::from(number),
        (Parameter::Real(number), _) => Value::from(number),
        (Parameter::Boolean(flag), true) => Value::from(flag),
        (Parameter::Boolean(flag), false) => Value::from(i64::from(flag)),
        (Parameter::Json(json), _) => Value::String(json.to_string()),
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
    let postgres = matches!(transaction.connection, Some(Connection::Postgres(_)));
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
