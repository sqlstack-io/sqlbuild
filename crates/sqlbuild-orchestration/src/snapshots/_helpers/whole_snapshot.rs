//! Whole-snapshot reads: decoded once per snapshot, in pages read by short transactions, within a shared memory budget.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::snapshots::constants::{
    DECODED_BODY_EXPANSION, SNAPSHOT_CACHE_KEPT, SNAPSHOT_DECODE_BUDGET_MIB, SNAPSHOT_NODE_PAGE,
};
use crate::snapshots::models::{DecodedSnapshot, SnapshotNode, SnapshotNodeCache};
use crate::snapshots::types::SnapshotNodes;
use dagnet_server::health::main::note_request::note_request;
use dagnet_server::snapshots::main::read_bodies::read_bodies;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
#[cfg(test)]
use std::cell::Cell;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

#[cfg(test)]
tokio::task_local! {
    /// The node definitions decoded so far for a task that counts them, outside the shared whole-snapshot decode.
    pub(crate) static DECODED: Cell<usize>;
}

/// Whole snapshots decoded, catalogs built from one, and node-state bodies serialized, in that order.
#[cfg(test)]
pub(crate) static COPIES: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
/// The index in [`COPIES`] of a whole-snapshot decode.
#[cfg(test)]
pub(crate) const DECODED_SNAPSHOT: usize = 0;
/// The index in [`COPIES`] of a catalog built from a decoded snapshot.
#[cfg(test)]
pub(crate) const BUILT_CATALOG: usize = 1;
/// The index in [`COPIES`] of a serialized node-state body.
#[cfg(test)]
pub(crate) const STATES_BODY: usize = 2;

/// Every store's decoded snapshots; snapshot IDs are unique, so stores never share an entry.
pub(crate) static SNAPSHOT_NODES: SnapshotNodeCache = SnapshotNodeCache::new();
/// Allows one background decode of a new publication at a time, so readers never queue behind several of them for the budget.
pub(crate) static WARMING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

const MIB: u64 = 1024 * 1024;

const HITS: usize = 0;
const MISSES: usize = 1;
const EVICTIONS: usize = 2;
const WAIT_MICROS: usize = 3;

/// The snapshot's cell, marked most recently used.
pub(crate) fn slot(cache: &SnapshotNodeCache, snapshot_id: Uuid) -> Arc<OnceCell<SnapshotNodes>> {
    let mut state = cache.slots.lock().unwrap_or_else(PoisonError::into_inner);
    state.clock += 1;
    let now = state.clock;
    if let Some(slot) = state
        .slots
        .iter_mut()
        .find(|slot| slot.snapshot_id == snapshot_id)
    {
        slot.used = now;
        return Arc::clone(&slot.cell);
    }
    let cell = Arc::new(OnceCell::new());
    state.slots.push(DecodedSnapshot {
        snapshot_id,
        used: now,
        bytes: 0,
        cell: Arc::clone(&cell),
    });
    cell
}

/// Every node of the snapshot from `cache`; the first reader decodes it within the budget while the others wait, then the least recently used snapshots are dropped until the rest fit the cache's capacity.
pub(crate) async fn cached_nodes(
    cache: &SnapshotNodeCache,
    store: &ControlStore,
    snapshot_id: Uuid,
) -> Result<SnapshotNodes, ControlError> {
    let cell = slot(cache, snapshot_id);
    let mut decoded: Option<u64> = None;
    let decoding = &mut decoded;
    let nodes = cell
        .get_or_try_init(|| async move {
            let read = read_budgeted(cache, store, snapshot_id);
            #[cfg(test)]
            let read =
                dagnet_store::store::testing::STATEMENTS.scope(std::cell::Cell::new(0), read);
            let (nodes, bytes) = read.await?;
            *decoding = Some(bytes);
            Ok::<_, ControlError>(Arc::new(nodes))
        })
        .await?;
    let nodes = Arc::clone(nodes);
    match decoded {
        Some(bytes) => {
            cache.counts[MISSES].fetch_add(1, Ordering::Relaxed);
            hold(cache, snapshot_id, bytes);
        }
        None => {
            cache.counts[HITS].fetch_add(1, Ordering::Relaxed);
        }
    }
    Ok(nodes)
}

/// Record the snapshot's decoded size, at least one byte so an empty snapshot counts as decoded, forget cells no reader waits on that never decoded, and drop the least recently used decoded snapshots, never this one, until the rest fit the capacity or only `SNAPSHOT_CACHE_KEPT` are left.
fn hold(cache: &SnapshotNodeCache, snapshot_id: Uuid, bytes: u64) {
    let mut state = cache.slots.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(slot) = state
        .slots
        .iter_mut()
        .find(|slot| slot.snapshot_id == snapshot_id)
    {
        slot.bytes = bytes.max(1);
    }
    state
        .slots
        .retain(|slot| slot.cell.initialized() || Arc::strong_count(&slot.cell) > 1);
    let capacity = cache.capacity.load(Ordering::Relaxed);
    while state.slots.iter().map(|slot| slot.bytes).sum::<u64>() > capacity
        && state.slots.iter().filter(|slot| slot.bytes > 0).count() > SNAPSHOT_CACHE_KEPT
    {
        let Some(oldest) = state
            .slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.snapshot_id != snapshot_id && slot.bytes > 0)
            .min_by_key(|(_, slot)| slot.used)
            .map(|(index, _)| index)
        else {
            break;
        };
        state.slots.remove(oldest);
        cache.counts[EVICTIONS].fetch_add(1, Ordering::Relaxed);
    }
}

/// One `key=value` line of what `cache` did since the last summary, which it resets, or `None` when nothing read or dropped a snapshot.
pub(crate) fn cache_summary(cache: &SnapshotNodeCache) -> Option<String> {
    let [hits, misses, evictions, wait] = [HITS, MISSES, EVICTIONS, WAIT_MICROS]
        .map(|count| cache.counts[count].swap(0, Ordering::Relaxed));
    if hits + misses + evictions == 0 {
        return None;
    }
    let (snapshots, held) = {
        let state = cache.slots.lock().unwrap_or_else(PoisonError::into_inner);
        let decoded = state.slots.iter().filter(|slot| slot.bytes > 0);
        (
            decoded.clone().count(),
            decoded.map(|slot| slot.bytes).sum::<u64>(),
        )
    };
    let mib = |bytes: u64| bytes as f64 / MIB as f64;
    Some(format!(
        "snapshot_cache hits={hits} misses={misses} evictions={evictions} held_snapshots={snapshots} \
         held_mib={:.1} capacity_mib={:.1} decode_wait_ms={}",
        mib(held),
        mib(cache.capacity.load(Ordering::Relaxed)),
        wait / 1000,
    ))
}

/// Every node of the snapshot and its estimated decoded bytes, decoded within `cache`'s budget: it waits until its estimate fits. Each page starts after the previous page's last row in the store's own key order, which under a locale collation differs from the decoded keys' byte order.
pub(crate) async fn read_budgeted(
    cache: &SnapshotNodeCache,
    store: &ControlStore,
    snapshot_id: Uuid,
) -> Result<(BTreeMap<String, SnapshotNode>, u64), ControlError> {
    #[cfg(test)]
    crate::snapshots::_helpers::whole_snapshot::count_copy(
        crate::snapshots::_helpers::whole_snapshot::DECODED_SNAPSHOT,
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
    let micros = u64::try_from(waited.elapsed().as_micros()).unwrap_or(u64::MAX);
    cache.counts[WAIT_MICROS].fetch_add(micros, Ordering::Relaxed);
    note_request(|timings| {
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
        let page =
            tokio::task::spawn_blocking(move || read_bodies::<SnapshotNode>(rows, "node_key"))
                .await??;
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
    Ok((nodes, compressed.saturating_mul(DECODED_BODY_EXPANSION)))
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
) -> Result<Vec<dagnet_store::store::types::Row>, ControlError> {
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

/// Count one copy of `kind`.
#[cfg(test)]
pub(crate) fn count_copy(kind: usize) {
    COPIES[kind].fetch_add(1, Ordering::SeqCst);
}

/// The copies made since the last call, which starts the next count.
#[cfg(test)]
pub(crate) fn take_copies() -> [usize; 3] {
    COPIES
        .each_ref()
        .map(|count| count.swap(0, Ordering::SeqCst))
}

/// Count `nodes` decoded definitions when the current task counts them.
#[cfg(test)]
pub(crate) fn count_decoded(nodes: usize) {
    let _ = DECODED.try_with(|count| count.set(count.get() + nodes));
}
