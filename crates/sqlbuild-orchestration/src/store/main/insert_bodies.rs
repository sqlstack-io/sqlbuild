//! Snapshot sources, node definitions and warehouse definitions share exact-content-addressed immutable bodies.

use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Store each body of `rows`, JSON arrays from `ControlTransaction::body_rows`, in `table` unless it already holds that hash, one statement per array; encoding the bodies is the caller's work, done before its transaction where it can be.
pub(crate) async fn insert_bodies(
    transaction: ControlTransaction,
    (table, hash_column): (&str, &str),
    rows: Vec<String>,
) -> Result<ControlTransaction, ControlError> {
    if rows.is_empty() {
        return Ok(transaction);
    }
    let source = transaction.json_rows("$1", &[("hash", "TEXT"), ("body", "TEXT")]);
    let body = transaction.unhex_value("j.body");
    let statement = format!(
        "INSERT INTO {table} ({hash_column}, body) SELECT j.hash, {body} FROM {source} WHERE true \
         ON CONFLICT DO NOTHING"
    );
    let mut transaction = transaction;
    for chunk in rows {
        (transaction, _) = query(transaction, &statement, vec![Parameter::Text(chunk)]).await?;
    }
    Ok(transaction)
}
