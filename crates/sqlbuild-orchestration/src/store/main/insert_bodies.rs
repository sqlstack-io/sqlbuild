//! Snapshot sources, node definitions and warehouse definitions share exact-content-addressed immutable bodies.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Store each hash's compressed body in `table` unless it already holds that hash, in a few statements however many bodies there are.
pub(crate) async fn insert_bodies(
    transaction: ControlTransaction,
    (table, hash_column): (&str, &str),
    bodies: BTreeMap<String, Vec<u8>>,
) -> Result<ControlTransaction, ControlError> {
    if bodies.is_empty() {
        return Ok(transaction);
    }
    let rows: Vec<Value> = bodies
        .into_iter()
        .map(|(hash, body)| json!({"hash": hash, "body": transaction.json_cell(Parameter::Bytes(body))}))
        .collect();
    let source = transaction.json_rows("$1", &[("hash", "TEXT"), ("body", "TEXT")]);
    let body = transaction.unhex_value("j.body");
    let statement = format!(
        "INSERT INTO {table} ({hash_column}, body) SELECT j.hash, {body} FROM {source} WHERE true \
         ON CONFLICT DO NOTHING"
    );
    let mut transaction = transaction;
    for chunk in ControlTransaction::json_chunks(rows) {
        (transaction, _) = query(
            transaction,
            &statement,
            vec![Parameter::Json(Value::Array(chunk))],
        )
        .await?;
    }
    Ok(transaction)
}
