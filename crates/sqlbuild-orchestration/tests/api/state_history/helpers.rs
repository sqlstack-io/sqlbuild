//! Builds, check results and store page counts for state history retention tests.

use chrono::{Duration, TimeZone, Utc};
use serde_json::{Value, json};

use uuid::Uuid;

use crate::api::tests::warehouse_history_helpers::{batch, fixture, seed_target};
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};
use crate::store::tests::store_helpers::{
    close_test_store, costliest_writer_turn, open_test_store,
};
use crate::store::tests::store_test_types::Backend;
use crate::warehouse_metadata::_helpers::mirror_pages::prune_history_page;
use crate::warehouse_metadata::main::ingest::ingest_audit_results::ingest_audit_results;
use crate::warehouse_metadata::main::ingest::ingest_fingerprints::ingest_fingerprints;
use crate::warehouse_metadata::main::ingest::prune_state_history::prune_state_history;
use crate::warehouse_metadata::models::{MetadataBatch, StateHistoryRetention, StateHistoryTable};

/// `builds` builds of `node`, an hour apart.
pub(crate) fn fingerprints(node: &str, builds: i64) -> Vec<Value> {
    let base = fixture("fingerprint_lookup.json")["record"].clone();
    (0..builds)
        .map(|build| {
            let mut record = base.clone();
            record["event_id"] = json!(format!("{node}-build-{build:03}"));
            record["state_schema"] = json!("main");
            record["node_name"] = json!(node);
            record["target_name"] = json!(node);
            record["run_id"] = json!(format!("{node}-run-{build:03}"));
            record["definition"] = json!(format!("SELECT {build} AS {node}_version"));
            record["ts"] = json!(at(build));
            record
        })
        .collect()
}

/// `results` results of check `binding`, an hour apart.
pub(crate) fn audit_results(binding: &str, results: i64) -> Vec<Value> {
    let base = fixture("audit_result_history.json")["record"].clone();
    (0..results)
        .map(|result| {
            let mut record = base.clone();
            record["result_id"] = json!(format!("{binding}-{result:03}"));
            record["binding_key"] = json!(binding);
            record["occurred_at"] = json!(at(result));
            record
        })
        .collect()
}

/// The time of the `index`th version.
pub(crate) fn at(index: i64) -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0)
        .single()
        .expect("time")
        + Duration::hours(index)
}

/// The newest of `count` versions, as the store renders it.
pub(crate) fn newest(count: i64) -> chrono::DateTime<Utc> {
    at(count - 1)
}

/// Rows kept per name and the newest time, by a `name, kept, newest` query.
pub(crate) async fn counts(
    store: &ControlStore,
    sql: &str,
) -> Vec<(String, usize, chrono::DateTime<Utc>)> {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, rows) = query(transaction, sql, Vec::<Parameter>::new())
        .await
        .expect("count");
    commit(transaction).await.expect("commit");
    rows.into_iter()
        .map(|row| {
            (
                row["name"].as_str().expect("name").to_owned(),
                usize::try_from(row["kept"].as_i64().expect("count")).expect("count"),
                serde_json::from_value(row["newest"].clone()).expect("newest"),
            )
        })
        .collect()
}

/// Page count, free pages and auto-vacuum mode of a SQLite store.
pub(crate) async fn pages(store: &ControlStore) -> (i64, i64, i64) {
    let ControlStore::Sqlite(path) = store else {
        panic!("SQLite store");
    };
    let connection = rusqlite::Connection::open(&**path).expect("open");
    let pragma = |name: &str| -> i64 {
        connection
            .query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
            .expect("pragma")
    };
    (
        pragma("page_count"),
        pragma("freelist_count"),
        pragma("auto_vacuum"),
    )
}

/// Builds of `node` whose metadata is about 128 KiB each, so pruning frees most of a store.
pub(crate) fn large_fingerprints(node: &str, builds: i64) -> Vec<Value> {
    let large = "x".repeat(128 * 1024);
    fingerprints(node, builds)
        .into_iter()
        .map(|mut record| {
            record["metadata_json"] =
                json!(format!("{{\"note\":\"{large}{}\"}}", record["run_id"]));
            record
        })
        .collect()
}

/// Rebuild a SQLite store in `mode` (`NONE` or `INCREMENTAL`) auto-vacuum.
pub(crate) fn set_auto_vacuum(store: &ControlStore, mode: &str) {
    let ControlStore::Sqlite(path) = store else {
        panic!("SQLite store");
    };
    rusqlite::Connection::open(&**path)
        .expect("open")
        .execute_batch(&format!("PRAGMA auto_vacuum={mode}; VACUUM"))
        .expect("auto-vacuum mode");
}

/// Store `records`, builds, for the location and reader session `seeded`, a page of 500 at a time.
pub(crate) async fn ingest_builds(store: &ControlStore, seeded: (Uuid, Uuid), records: &[Value]) {
    for page in records.chunks(500) {
        ingest_fingerprints(
            store,
            (seeded.0, "development"),
            &batch(seeded.1, "fingerprints", page.to_vec()),
        )
        .await
        .expect("fingerprint ingestion");
    }
}

/// On a fresh SQLite store, one node with 101 builds beside `kept_nodes` other nodes with one build each: the VM steps of the costliest writer turn pruning it to one build per node.
pub(crate) async fn pruning_turn_steps(kept_nodes: usize) -> u64 {
    let fixture_store = open_test_store(Backend::Sqlite).await.expect("store");
    let store = &fixture_store.store;
    let seeded = seed_target(store).await;
    let mut records = fingerprints("orders", 101);
    for node in 0..kept_nodes {
        records.extend(fingerprints(&format!("node_{node:05}"), 1));
    }
    ingest_builds(store, seeded, &records).await;
    let ((), (_, steps)) = costliest_writer_turn(async {
        prune_state_history(store, StateHistoryRetention::versions(1).expect("one"))
            .await
            .expect("prune");
    })
    .await;
    close_test_store(fixture_store).await;
    steps
}

/// One metadata batch of `kind` from reader session `session_id`, scanning state schema `main` in `database`, with each record's state database set to match.
fn batch_in(
    session_id: Uuid,
    (kind, database): (&str, Option<&str>),
    records: Vec<Value>,
) -> MetadataBatch {
    let records: Vec<Value> = records
        .into_iter()
        .map(|mut record| {
            record["state_database"] = json!(database);
            record
        })
        .collect();
    serde_json::from_value(json!({"kind": kind, "session_id": session_id, "generation": 1, "records": records,
        "scan": {"scan_id": Uuid::now_v7(), "location": {"database": database, "schema": "main"}, "complete": false}}))
    .expect("batch")
}

/// On a fresh `backend` store, 12 builds of `orders` and 12 results of `orders.valid_orders`, each in a state namespace with no database and in one in database `analytics`, pruned to `versions`: rows kept per namespace, named `database node` or `database check`, in name order.
pub(crate) async fn namespace_counts(backend: Backend, versions: u16) -> Vec<(String, usize)> {
    let fixture_store = open_test_store(backend).await.expect("store");
    let store = &fixture_store.store;
    let (location, session_id) = seed_target(store).await;
    let scope = (location, "development");
    for database in [None, Some("analytics")] {
        ingest_fingerprints(
            store,
            scope,
            &batch_in(
                session_id,
                ("fingerprints", database),
                fingerprints("orders", 12),
            ),
        )
        .await
        .expect("fingerprint ingestion");
        ingest_audit_results(
            store,
            scope,
            &batch_in(
                session_id,
                ("audit_results", database),
                audit_results("orders.valid_orders", 12),
            ),
        )
        .await
        .expect("check result ingestion");
    }
    prune_state_history(
        store,
        StateHistoryRetention::versions(versions).expect("limit"),
    )
    .await
    .expect("prune");
    let mut kept: Vec<(String, usize)> = Vec::new();
    for sql in [
        "SELECT COALESCE(state_database, '(none)') || ' ' || node_name AS name, COUNT(*) AS kept, MAX(observed_at) AS newest \
         FROM sqb_warehouse_fingerprints GROUP BY 1 ORDER BY 1",
        "SELECT COALESCE(state_database, '(none)') || ' ' || binding_key AS name, COUNT(*) AS kept, MAX(observed_at) AS newest \
         FROM sqb_warehouse_audit_results GROUP BY 1 ORDER BY 1",
    ] {
        kept.extend(
            counts(store, sql)
                .await
                .into_iter()
                .map(|(name, rows, _)| (name, rows)),
        );
    }
    close_test_store(fixture_store).await;
    kept.sort();
    kept
}

/// The build numbers of `orders` the store holds.
async fn orders_builds(store: &ControlStore) -> std::collections::BTreeSet<i64> {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, rows) = query(
        transaction,
        "SELECT source_event_id FROM sqb_warehouse_fingerprints WHERE node_name='orders'",
        Vec::<Parameter>::new(),
    )
    .await
    .expect("builds");
    commit(transaction).await.expect("commit");
    rows.iter()
        .map(|row| {
            let id = row["source_event_id"].as_str().expect("source event ID");
            id.rsplit('-')
                .next()
                .and_then(|build| build.parse().ok())
                .expect("build number")
        })
        .collect()
}

/// On a fresh `backend` store, `builds.0` builds of `orders` pruned to `versions` a page at a time, with `builds.1` newer builds stored after the first page: the builds held once that pass ends, and after one more pass.
pub(crate) async fn interrupted_prune(
    backend: Backend,
    versions: u16,
    builds: (i64, i64),
) -> (
    std::collections::BTreeSet<i64>,
    std::collections::BTreeSet<i64>,
) {
    let fixture_store = open_test_store(backend).await.expect("store");
    let store = &fixture_store.store;
    let seeded = seed_target(store).await;
    ingest_builds(store, seeded, &fingerprints("orders", builds.0)).await;
    let page = (StateHistoryTable::Fingerprints, i64::from(versions));
    let (_, after) = prune_history_page(store, page, None)
        .await
        .expect("first page");
    assert!(after.is_some(), "the builds take more than one page");
    let newer: Vec<Value> = fingerprints("orders", builds.0 + builds.1)
        .split_off(usize::try_from(builds.0).expect("builds"));
    ingest_builds(store, seeded, &newer).await;
    let (_, after) = prune_history_page(store, page, after)
        .await
        .expect("second page");
    assert!(after.is_none(), "the second page is the last");
    let through_pass = orders_builds(store).await;
    prune_state_history(
        store,
        StateHistoryRetention::versions(versions).expect("limit"),
    )
    .await
    .expect("next pass");
    let next_pass = orders_builds(store).await;
    close_test_store(fixture_store).await;
    (through_pass, next_pass)
}
