//! A complete reconcile removes the mirrored records its state table no longer holds.

use uuid::Uuid;

use crate::store::errors::ControlError;
use crate::store::main::{commit::commit, query::query};
use crate::store::models::{Change, ControlStore, Parameter};
use crate::warehouse_metadata::_helpers::ingestion::begin_ingestion;
use crate::warehouse_metadata::_helpers::record_hashes::{namespace, reconciled_table};
use crate::warehouse_metadata::constants::{RECORD_HASH_CHARS, RECORD_REMOVAL_CHUNK};
use crate::warehouse_metadata::models::{WarehouseRecordRemoval, WarehouseSyncResponse};

/// Remove the request's hashes from one state table's mirror in its namespace, with every row there that still has no hash: a complete read uploads each record the server lacks, which gives its row a hash, so a row still without one is no longer in the table. Each transaction deletes at most a chunk of rows, so writers never wait long.
pub async fn remove_records(
    store: &ControlStore,
    scope: (Uuid, &str),
    request: &WarehouseRecordRemoval,
) -> Result<WarehouseSyncResponse, ControlError> {
    let table = reconciled_table(request.kind)?;
    if request.generation < 1
        || request.location.schema.trim().is_empty()
        || request.hashes.len() > RECORD_REMOVAL_CHUNK
        || request.hashes.iter().any(|hash| {
            hash.len() != RECORD_HASH_CHARS || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
    {
        return Err(ControlError::Invalid(format!(
            "a record removal needs a positive generation, a state schema and at most {RECORD_REMOVAL_CHUNK} hashes of {RECORD_HASH_CHARS} hex characters"
        )));
    }
    let (condition, mut parameters) = namespace(scope, &request.location);
    let first_hash = parameters.len() + 1;
    parameters.extend(request.hashes.iter().cloned().map(Parameter::Text));
    let named = if request.hashes.is_empty() {
        String::new()
    } else {
        format!(
            "record_hash IN ({}) OR ",
            Parameter::placeholders(first_hash..=parameters.len())
        )
    };
    parameters.push(Parameter::Integer(
        i64::try_from(RECORD_REMOVAL_CHUNK).unwrap_or(i64::MAX),
    ));
    let sql = format!(
        "DELETE FROM {table} WHERE event_id IN (SELECT event_id FROM {table} WHERE {condition} \
         AND ({named}record_hash IS NULL) LIMIT ${}) RETURNING event_id",
        parameters.len()
    );
    let mut applied = false;
    loop {
        let mut transaction =
            begin_ingestion(store, scope, (request.session_id, request.generation)).await?;
        let removed;
        (transaction, removed) = query(transaction, &sql, parameters.clone()).await?;
        if !removed.is_empty() {
            applied = true;
            transaction
                .changes
                .insert(Change::NodeStatus(scope.0, scope.1.into()));
        }
        commit(transaction).await?;
        if removed.len() < RECORD_REMOVAL_CHUNK {
            return Ok(WarehouseSyncResponse {
                applied,
                mirrored_records: None,
            });
        }
    }
}
