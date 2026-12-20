//! A reconcile learns which records the server already mirrors, so it uploads only the rest.

use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::begin_fenced;
use crate::warehouse_metadata::_helpers::mirror_pages::{namespace, reconciled_table};
use crate::warehouse_metadata::constants::RECORD_HASH_PAGE;
use crate::warehouse_metadata::models::{WarehouseRecordHashRead, WarehouseRecordHashes};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// The record hashes one state table's mirror holds in the request's namespace, in hash order after its cursor; rows without a hash are left out, so a reconcile uploads them again.
pub async fn read_record_hashes(
    store: &ControlStore,
    scope: (Uuid, &str),
    request: &WarehouseRecordHashRead,
) -> Result<WarehouseRecordHashes, ControlError> {
    let table = reconciled_table(request.kind)?;
    let transaction = begin_fenced(
        store,
        scope,
        (request.session_id, request.generation),
        TransactionMode::Read,
    )
    .await?;
    let (condition, mut parameters) = namespace(scope, &request.location);
    parameters.push(Parameter::Text(request.after.clone().unwrap_or_default()));
    let after = parameters.len();
    parameters.push(Parameter::Integer(
        i64::try_from(RECORD_HASH_PAGE + 1).unwrap_or(i64::MAX),
    ));
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT DISTINCT record_hash FROM {table} WHERE {condition} AND record_hash IS NOT NULL \
             AND record_hash>${after} ORDER BY record_hash LIMIT ${}",
            after + 1
        ),
        parameters,
    )
    .await?;
    commit(transaction).await?;
    let mut hashes: Vec<String> = rows
        .iter()
        .filter_map(|row| row["record_hash"].as_str().map(str::to_owned))
        .collect();
    let next = (hashes.len() > RECORD_HASH_PAGE).then(|| {
        hashes.truncate(RECORD_HASH_PAGE);
        hashes.last().cloned().unwrap_or_default()
    });
    Ok(WarehouseRecordHashes { hashes, next })
}
