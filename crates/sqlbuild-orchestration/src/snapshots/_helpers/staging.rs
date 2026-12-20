//! A publication's content-addressed bodies go into the store before its writer turn, one bounded chunk per turn, so a large publication holds the writer no longer than one chunk at a time while health reports and heartbeats wait.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::snapshots::constants::BODY_TABLES;
use dagnet_store::store::constants::JSON_STATEMENT_BYTES;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::insert_bodies::insert_bodies;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// Characters a body row adds to its statement's JSON beyond its hash and hexadecimal body: field names, quotes, braces and a comma.
const BODY_ROW_OVERHEAD: usize = 32;

/// Store the bodies of `bodies`, listed by `BODY_TABLES`, that the store doesn't hold yet, each chunk in its own writer turn, encoded off the async workers before that turn opens; which it holds is read in the read-only `transaction`, which takes no turn.
pub(crate) async fn stage_bodies(
    mut transaction: ControlTransaction,
    bodies: &[BTreeMap<&str, &[u8]>; 3],
) -> Result<(), ControlError> {
    let store: ControlStore = transaction.store.clone();
    let mut unstored: Vec<BTreeSet<String>> = Vec::with_capacity(BODY_TABLES.len());
    for (table, tables_bodies) in BODY_TABLES.into_iter().zip(bodies) {
        let missing;
        (transaction, missing) = missing_hashes(transaction, table, tables_bodies.keys()).await?;
        unstored.push(missing);
    }
    commit(transaction).await?;
    for ((table, tables_bodies), missing) in BODY_TABLES.into_iter().zip(bodies).zip(&unstored) {
        for chunk in body_chunks(tables_bodies, missing) {
            let chunk: BTreeMap<String, Vec<u8>> = chunk
                .into_iter()
                .map(|(hash, body)| (hash.to_owned(), body.to_vec()))
                .collect();
            let rows: Vec<String> =
                tokio::task::spawn_blocking(move || ControlTransaction::body_rows(chunk)).await?;
            let transaction = begin(&store, TransactionMode::Write).await?;
            commit(insert_bodies(transaction, table, rows).await?).await?;
        }
    }
    Ok(())
}

/// Store the bodies of `bodies` the store still lacks in `transaction`: none after `stage_bodies`, unless retention collected one that only an expiring snapshot shared since, so the encoding here is rare.
pub(crate) async fn insert_missing_bodies(
    mut transaction: ControlTransaction,
    bodies: &[BTreeMap<&str, &[u8]>; 3],
) -> Result<ControlTransaction, ControlError> {
    for (table, tables_bodies) in BODY_TABLES.into_iter().zip(bodies) {
        let missing;
        (transaction, missing) = missing_hashes(transaction, table, tables_bodies.keys()).await?;
        let missing: BTreeMap<String, Vec<u8>> = missing
            .into_iter()
            .filter_map(|hash| {
                let body = tables_bodies.get(hash.as_str())?.to_vec();
                Some((hash, body))
            })
            .collect();
        transaction =
            insert_bodies(transaction, table, ControlTransaction::body_rows(missing)).await?;
    }
    Ok(transaction)
}

/// Which of `hashes` `table` doesn't hold, in a few statements however many there are.
async fn missing_hashes<'a>(
    mut transaction: ControlTransaction,
    (table, column): (&str, &str),
    hashes: impl Iterator<Item = &'a &'a str>,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let rows: Vec<Value> = hashes.map(|hash| json!({"hash": hash})).collect();
    let mut missing: BTreeSet<String> = BTreeSet::new();
    if rows.is_empty() {
        return Ok((transaction, missing));
    }
    let source = transaction.json_rows("$1", &[("hash", "TEXT")]);
    let statement = format!(
        "SELECT j.hash FROM {source} WHERE NOT EXISTS (SELECT 1 FROM {table} t WHERE t.{column}=j.hash)"
    );
    for chunk in ControlTransaction::json_chunks(rows) {
        let found;
        (transaction, found) = query(
            transaction,
            &statement,
            vec![Parameter::Json(Value::Array(chunk))],
        )
        .await?;
        missing.extend(
            found
                .iter()
                .filter_map(|row| row.get("hash").and_then(Value::as_str).map(str::to_owned)),
        );
    }
    Ok((transaction, missing))
}

/// The bodies of `missing`, split so each part's statement stays within `JSON_STATEMENT_BYTES` as `insert_bodies` writes it: hexadecimal, twice its bytes; a larger body goes alone.
fn body_chunks<'a>(
    bodies: &BTreeMap<&'a str, &'a [u8]>,
    missing: &BTreeSet<String>,
) -> Vec<Vec<(&'a str, &'a [u8])>> {
    let mut chunks: Vec<Vec<(&str, &[u8])>> = Vec::new();
    let mut bytes = 0;
    for (hash, body) in bodies.iter().filter(|(hash, _)| missing.contains(**hash)) {
        let size = hash.len() + 2 * body.len() + BODY_ROW_OVERHEAD;
        if chunks.is_empty() || bytes + size > JSON_STATEMENT_BYTES {
            chunks.push(Vec::new());
            bytes = 0;
        }
        bytes += size;
        if let Some(chunk) = chunks.last_mut() {
            chunk.push((hash, body));
        }
    }
    chunks
}
