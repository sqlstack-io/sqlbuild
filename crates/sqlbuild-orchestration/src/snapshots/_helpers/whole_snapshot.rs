//! Whole-snapshot reads: decoded once per snapshot, in pages read by short transactions, within a shared memory budget.

use std::collections::BTreeMap;
use std::sync::Arc;

use std::sync::atomic::Ordering;

use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::health::main::note_request::note_request;
use crate::snapshots::_helpers::reading::read_nodes;
use crate::snapshots::constants::{
    DECODED_BODY_EXPANSION, SNAPSHOT_DECODE_BUDGET_MIB, SNAPSHOT_NODE_CACHE_ENTRIES,
    SNAPSHOT_NODE_PAGE,
};
use crate::snapshots::main::reads::snapshot_cell::snapshot_cell;
use crate::snapshots::models::{SnapshotNode, SnapshotNodeCache};
use crate::snapshots::types::SnapshotNodes;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// Every store's decoded snapshots; snapshot IDs are unique, so stores never share an entry.
pub(crate) static SNAPSHOT_NODES: SnapshotNodeCache = SnapshotNodeCache::new();
/// Allows one background decode of a new publication at a time, so readers never queue behind several of them for the budget.
pub(crate) static WARMING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

const MIB: u64 = 1024 * 1024;

/// The snapshot's cell, marked most recently used; adding one drops the least recently used beyond the limit.
pub(crate) fn slot(cache: &SnapshotNodeCache, snapshot_id: Uuid) -> Arc<OnceCell<SnapshotNodes>> {
    snapshot_cell(&cache.slots, ((), snapshot_id), SNAPSHOT_NODE_CACHE_ENTRIES)
}

/// Every node of the snapshot, decoded within `cache`'s budget: it waits until its estimate fits. Each page starts after the previous page's last row in the store's own key order, which under a locale collation differs from the decoded keys' byte order.
pub(crate) async fn read_budgeted(
    cache: &SnapshotNodeCache,
    store: &ControlStore,
    snapshot_id: Uuid,
) -> Result<BTreeMap<String, SnapshotNode>, ControlError> {
    #[cfg(test)]
    crate::store::_helpers::copy_count::count_copy(
        crate::store::_helpers::copy_count::DECODED_SNAPSHOT,
    );
    let (count, compressed) = stored_size(store, snapshot_id).await?;
    let estimate = compressed
        .saturating_mul(DECODED_BODY_EXPANSION)
        .div_ceil(MIB);
    let permits = u32::try_from(estimate)
        .unwrap_or(u32::MAX)
        .clamp(1, SNAPSHOT_DECODE_BUDGET_MIB);
    let waited: std::time::Instant = std::time::Instant::now();
    let _reserved = cache
        .budget
        .acquire_many(permits)
        .await
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    note_request(|timings| {
        let micros = u64::try_from(waited.elapsed().as_micros()).unwrap_or(u64::MAX);
        timings
            .decode_wait_micros
            .fetch_add(micros, Ordering::Relaxed);
        timings.decoded.0.fetch_add(count as u64, Ordering::Relaxed);
        timings.decoded.1.fetch_add(compressed, Ordering::Relaxed);
    });
    let mut nodes: BTreeMap<String, SnapshotNode> = BTreeMap::new();
    let mut after: Option<String> = None;
    loop {
        let rows = node_page(store, snapshot_id, after.as_deref()).await?;
        let full = rows.len() == SNAPSHOT_NODE_PAGE;
        after = rows
            .last()
            .and_then(|row| row.get("node_key"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let page = tokio::task::spawn_blocking(move || read_nodes(rows)).await??;
        nodes.extend(page);
        if !full || after.is_none() {
            break;
        }
    }
    if nodes.len() != count {
        return Err(ControlError::Invalid(format!(
            "snapshot {snapshot_id} changed while it was read"
        )));
    }
    Ok(nodes)
}

/// How many nodes the snapshot has and their definitions' compressed bytes.
async fn stored_size(
    store: &ControlStore,
    snapshot_id: Uuid,
) -> Result<(usize, u64), ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let length = match store {
        ControlStore::Postgres(_) => "octet_length",
        ControlStore::Sqlite(_) => "length",
    };
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT COUNT(*) AS nodes, COALESCE(SUM({length}(d.body)), 0) AS bytes \
             FROM sqb_snapshot_nodes n JOIN sqb_node_definitions d ON d.node_hash=n.node_hash \
             WHERE n.snapshot_id=$1"
        ),
        vec![Parameter::Id(snapshot_id)],
    )
    .await?;
    commit(transaction).await?;
    let number = |name: &str| {
        rows.first()
            .and_then(|row| row.get(name))
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| {
                ControlError::Invalid(format!("snapshot {snapshot_id} has no {name} count"))
            })
    };
    let nodes = usize::try_from(number("nodes")?)
        .map_err(|error| ControlError::Invalid(format!("snapshot node count: {error}")))?;
    Ok((nodes, number("bytes")?))
}

/// The next page of the snapshot's nodes after `after`, by key, read and committed before anything is decoded.
async fn node_page(
    store: &ControlStore,
    snapshot_id: Uuid,
    after: Option<&str>,
) -> Result<Vec<crate::store::types::Row>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let mut parameters = vec![Parameter::Id(snapshot_id)];
    let cursor = match after {
        Some(after) => {
            parameters.push(Parameter::Text(after.to_owned()));
            " AND n.node_key>$2"
        }
        None => "",
    };
    let select = format!(
        "SELECT n.node_key, {} AS body FROM sqb_snapshot_nodes n JOIN sqb_node_definitions d \
         ON d.node_hash=n.node_hash WHERE n.snapshot_id=$1{cursor} ORDER BY n.node_key LIMIT {SNAPSHOT_NODE_PAGE}",
        transaction.hex_column("d.body"),
    );
    let (transaction, rows) = query(transaction, &select, parameters).await?;
    commit(transaction).await?;
    Ok(rows)
}
