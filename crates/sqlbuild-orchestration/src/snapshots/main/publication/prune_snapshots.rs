//! Snapshot expiry is by reference: anything a retained row points at stays, and content follows.

use uuid::Uuid;

use crate::snapshots::constants::{
    CONTENT, CONTENT_HASH_CHUNK, FIRST_SNAPSHOT_TARGET, NEXT_SNAPSHOT_TARGET, SNAPSHOT_CANDIDATES,
    SNAPSHOT_RETENTION_BATCH,
};
use crate::snapshots::models::SnapshotRetention;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// Each target's snapshots past the limit go a page per writer turn, oldest first; a repeated or interrupted pass finds only what is still expired, and a snapshot something still references waits for a later pass.
pub(crate) async fn prune_snapshots(
    store: &ControlStore,
    retention: SnapshotRetention,
) -> Result<usize, ControlError> {
    let mut deleted = 0;
    let mut scope: Option<(Uuid, String)> = None;
    loop {
        let transaction = begin(store, TransactionMode::Read).await?;
        let (transaction, rows) = match &scope {
            None => query(transaction, FIRST_SNAPSHOT_TARGET, vec![]).await?,
            Some((location, target)) => {
                query(
                    transaction,
                    NEXT_SNAPSHOT_TARGET,
                    vec![Parameter::Id(*location), Parameter::Text(target.clone())],
                )
                .await?
            }
        };
        commit(transaction).await?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(deleted);
        };
        let location: Uuid = serde_json::from_value(row["location_id"].clone())
            .map_err(|error| ControlError::Schema(error.to_string()))?;
        let target: String = row["target"].as_str().unwrap_or_default().to_owned();
        let mut after = Some(0);
        while let Some(generation) = after {
            let expired;
            (expired, after) =
                prune_target_page(store, retention, (location, &target), generation).await?;
            deleted += expired;
        }
        scope = Some((location, target));
    }
}

/// In one writer turn, collect the snapshots past the limit among the next page of location `location`'s `target` after generation `after`; how many went, and the generation the next page starts after, none once this page was the last.
async fn prune_target_page(
    store: &ControlStore,
    retention: SnapshotRetention,
    (location, target): (Uuid, &str),
    after: i64,
) -> Result<(usize, Option<i64>), ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, rows) = query(
        transaction,
        SNAPSHOT_CANDIDATES,
        vec![
            Parameter::Id(location),
            Parameter::Text(target.to_owned()),
            Parameter::Integer(after),
            Parameter::Integer(retention.kept()),
            Parameter::Integer(SNAPSHOT_RETENTION_BATCH as i64),
        ],
    )
    .await?;
    let mut expired: Vec<Uuid> = Vec::with_capacity(rows.len());
    for row in rows
        .iter()
        .filter(|row| row["referenced"].as_i64() == Some(0))
    {
        expired.push(
            serde_json::from_value(row["snapshot_id"].clone())
                .map_err(|error| ControlError::Schema(error.to_string()))?,
        );
    }
    let next = rows
        .last()
        .and_then(|row| row["generation"].as_i64())
        .filter(|_| rows.len() == SNAPSHOT_RETENTION_BATCH);
    let transaction = delete_snapshots(transaction, &expired).await?;
    commit(transaction).await?;
    Ok((expired.len(), next))
}

async fn delete_snapshots(
    mut transaction: ControlTransaction,
    expired: &[Uuid],
) -> Result<ControlTransaction, ControlError> {
    if expired.is_empty() {
        return Ok(transaction);
    }
    let expired_list = Parameter::placeholders(1..=expired.len());
    let ids: Vec<Parameter> = expired.iter().copied().map(Parameter::Id).collect();
    let mut hashes: Vec<Vec<String>> = Vec::with_capacity(CONTENT.len());
    for ((table, column), _, _) in CONTENT {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!("SELECT DISTINCT {column} FROM {table} WHERE snapshot_id IN ({expired_list})"),
            ids.clone(),
        )
        .await?;
        hashes.push(
            rows.iter()
                .filter_map(|row| row[column].as_str().map(str::to_owned))
                .collect(),
        );
    }
    for table in [
        "sqb_snapshot_sources",
        "sqb_snapshot_nodes",
        "sqb_snapshot_documents",
        "sqb_snapshot_changes",
        "sqb_snapshots",
    ] {
        (transaction, _) = query(
            transaction,
            &format!("DELETE FROM {table} WHERE snapshot_id IN ({expired_list})"),
            ids.clone(),
        )
        .await?;
    }
    for (((table, column), content, elsewhere), hashes) in CONTENT.iter().zip(hashes) {
        for chunk in hashes.chunks(CONTENT_HASH_CHUNK) {
            let placeholders = Parameter::placeholders(1..=chunk.len());
            (transaction, _) = query(
                transaction,
                &format!(
                    "DELETE FROM {content} WHERE {column} IN ({placeholders}) AND NOT EXISTS \
                     (SELECT 1 FROM {table} n WHERE n.{column}={content}.{column}){elsewhere}"
                ),
                chunk.iter().cloned().map(Parameter::Text).collect(),
            )
            .await?;
        }
    }
    Ok(transaction)
}
