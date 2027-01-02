//! A small served copy and the state fixture that holds the same facts.

use std::cell::{Cell, RefCell};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::tests::warehouse_history_helpers::seed_target;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::control_store::tests::store_helpers::{
    close_test_store, open_test_store, open_test_store_with,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::warehouse_metadata::_helpers::ingestion::scoped_event_id;
use crate::warehouse_metadata::_helpers::mirror_pages::record_hash;
use crate::warehouse_metadata::main::ingest::ingest_fingerprints::ingest_fingerprints;
use crate::warehouse_metadata::main::ingest::ingest_janitor_events::ingest_janitor_events;
use crate::warehouse_metadata::main::ingest::ingest_migrations::ingest_migrations;
use crate::warehouse_metadata::main::ingest::ingest_old_name_views::ingest_old_name_views;
use crate::warehouse_metadata::main::location_reads::read_compatibility_views::read_compatibility_views;
use crate::warehouse_metadata::main::reconcile::read_record_hashes::read_record_hashes;
use crate::warehouse_metadata::main::reconcile::remove_records::remove_records;
use crate::warehouse_metadata::models::{
    CompatibilityViewsRead, MetadataBatch, MetadataScan, WarehouseHistoryKind,
    WarehouseJanitorRecord, WarehouseRecordHashRead, WarehouseRecordRemoval,
    WarehouseStateLocation,
};
use crate::warehouse_metadata::tests::test_types::{
    IngestPage, IngestPageCostTestCase, PageCost, ReconcileOutcome,
};
use dagnet_store::store::constants::WRITER_STATEMENT_BUDGET;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, StoreHost, TransactionMode};
use dagnet_store::store::testing::{HOLD_CPU, LONGEST_HOLD, STATEMENTS, TRANSACTIONS};

/// A copy as the server serves it: a relation, one whose columns the sync could not read, a build's work relation, a fingerprint, a run, an observation and a consumption row.
pub(crate) fn served_copy() -> Value {
    json!({
        "synced_at": "2026-03-01T12:00:00Z",
        "relations": [{"state_database": "WAREHOUSE", "state_schema": "SHOP", "name": "ORDERS",
            "relation_type": "TABLE", "columns": [{"name": "ID", "data_type": "NUMBER"}]},
            {"state_database": "WAREHOUSE", "state_schema": "SHOP", "name": "ORDERS__STAGING",
            "relation_type": "TABLE", "columns": null, "work_relation": true},
            {"state_database": "WAREHOUSE", "state_schema": "SHOP", "name": "RETURNS",
            "relation_type": "VIEW", "columns": null}],
        "fingerprints": [{"event_id": "fingerprint-1", "state_database": "WAREHOUSE", "state_schema": "SHOP",
            "node_type": "model", "node_name": "orders", "target_database": "WAREHOUSE",
            "target_schema": "SHOP", "target_name": "ORDERS", "run_id": "run-1",
            "definition_hash": "definition", "version_hash": "version", "schema_fingerprint": "id:NUMBER",
            "definition": "SELECT 1 AS id", "metadata_json": "{}", "ts": "2026-03-01T10:00:00Z"}],
        "latest_runs": [{"state_database": "WAREHOUSE", "state_schema": "SHOP", "node_type": "model",
            "node_name": "orders", "run_id": "run-1"}],
        "observations": [{"state_database": "WAREHOUSE", "state_schema": "SHOP",
            "observation_id": "observation-1", "kind": "cursor_max", "node": "orders",
            "cursor_type": "integer", "value": "41", "run_id": "run-1",
            "observed_at": "2026-03-01T10:00:01Z"}],
        "consumption": [{"state_database": "WAREHOUSE", "state_schema": "SHOP", "execution_id": "execution-1",
            "phase": "succeeded", "run_id": "run-1", "node_type": "model", "node_name": "orders",
            "target_database": "WAREHOUSE", "target_schema": "SHOP", "target_name": "ORDERS",
            "version_hash": "version", "input_count": 0, "input_kind": null, "input_name": null,
            "input_version": null, "recorded_at": "2026-03-01T10:00:00Z"}],
        "version": "mirror-7",
    })
}

/// The same facts as a stored state fixture holds them, the work relation apart from the relations plans read.
pub(crate) fn stored_parts() -> Value {
    let location = json!({"database": "WAREHOUSE", "schema": "SHOP"});
    json!({
        "provenance": {"synced_at": "2026-03-01T12:00:00Z", "version": "mirror-7"},
        "relations": [{"database": "WAREHOUSE", "schema": "SHOP", "name": "ORDERS", "relation_type": "TABLE",
            "columns": [{"name": "ID", "data_type": "NUMBER"}]},
            {"database": "WAREHOUSE", "schema": "SHOP", "name": "RETURNS", "relation_type": "VIEW",
            "columns": null}],
        "work_relations": [{"database": "WAREHOUSE", "schema": "SHOP", "name": "ORDERS__STAGING",
            "relation_type": "TABLE", "columns": null}],
        "fingerprints": [{"location": location, "node_type": "model", "node_name": "orders",
            "target_database": "WAREHOUSE", "target_schema": "SHOP", "target_name": "ORDERS",
            "run_id": "run-1", "definition_hash": "definition", "version_hash": "version",
            "schema_fingerprint": "id:NUMBER", "definition": "SELECT 1 AS id", "metadata_json": "{}",
            "ts": "2026-03-01T10:00:00Z"}],
        "latest_runs": [{"location": location, "node_type": "model", "node_name": "orders", "run_id": "run-1"}],
        "observations": [{"location": location, "kind": "cursor_max", "node": "orders",
            "cursor_type": "integer", "value": "41", "run_id": "run-1",
            "observed_at": "2026-03-01T10:00:01Z"}],
        "consumption": [{"location": location, "execution_id": "execution-1", "phase": "succeeded",
            "run_id": "run-1", "node_type": "model", "node_name": "orders",
            "target_database": "WAREHOUSE", "target_schema": "SHOP", "target_name": "ORDERS",
            "version_hash": "version", "input_count": 0, "input_kind": null, "input_name": null,
            "input_version": null, "recorded_at": "2026-03-01T10:00:00Z"}],
        "has_consumption": true,
    })
}

/// One location's mirrored fingerprints after it delivered a page of `records` rows once in full, or first only its leading `committed` rows (what a delivery cut off after its first chunks committed) and then the whole page again: each row's source id and stored record, in id order, whether the last delivery applied anything, and whether the rows match a clean delivery's at another location.
pub(crate) async fn redelivered_fingerprints(
    backend: Backend,
    (records, committed): (usize, Option<usize>),
) -> Option<(Vec<String>, bool, bool)> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    crate::store_migrations::main::migrate_store::migrate_store(store)
        .await
        .expect("migrate");
    let page: Vec<Value> = fingerprint_records(records);
    let clean: Uuid = create_location(store, "orders", "test-admin")
        .await
        .expect("clean location");
    let retried: Uuid = create_location(store, "inventory", "test-admin")
        .await
        .expect("retried location");
    deliver(store, clean, &[page.as_slice()]).await;
    let leading: &[Value] = &page[..committed.unwrap_or(0)];
    let applied: bool = deliver(store, retried, &[leading, page.as_slice()]).await;
    let clean_rows: Vec<(String, String)> = mirrored(store, clean).await;
    let retried_rows: Vec<(String, String)> = mirrored(store, retried).await;
    close_test_store(fixture).await;
    Some((
        retried_rows.iter().map(|(id, _)| id.clone()).collect(),
        applied,
        retried_rows == clean_rows,
    ))
}

/// `count` fingerprints of one model, each its own build with its own run.
fn fingerprint_records(count: usize) -> Vec<Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/duckshop/edge_cases/orchestration/fingerprint_lookup.json");
    let data: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("fixture"))
        .expect("fingerprint inputs");
    (0..count)
        .map(|index| {
            let mut record = data["record"].clone();
            record["event_id"] = json!(format!("orders-build-{index:04}"));
            record["run_id"] = json!(format!("orders-run-{index:04}"));
            record
        })
        .collect()
}

/// Publish `location`'s first snapshot and start its reader session.
async fn reader_session(store: &ControlStore, location: Uuid) -> Uuid {
    publish_snapshot(store, &snapshot(location))
        .await
        .expect("snapshot");
    let session_id: Uuid = Uuid::now_v7();
    report_location_health(
        store,
        location,
        &LocationHealthReport {
            event_id: Uuid::now_v7(),
            session_id,
            target: "development".into(),
            health: LocationHealth::Heartbeat {},
        },
    )
    .await
    .expect("reader session");
    session_id
}

/// A fingerprint page of `records` from `session_id`.
fn fingerprint_page(session_id: Uuid, records: &[Value]) -> MetadataBatch {
    serde_json::from_value(json!({"kind": "fingerprints",
        "session_id": session_id, "generation": 1, "records": records}))
    .expect("batch")
}

/// One location's fingerprints after a delivery of `records` rows was cut off: it waited behind another writer, and a third writer queued behind it counted the mirrored rows and stopped the delivery once its turn came, which on a page that commits in chunks falls between two of them. Then the whole page went again. The rows the cut-off delivery left, whether the retry applied anything, and whether the rows match a clean delivery's at another location.
pub(crate) async fn interrupted_fingerprints(
    backend: Backend,
    records: usize,
) -> Option<(usize, bool, bool)> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    crate::store_migrations::main::migrate_store::migrate_store(store)
        .await
        .expect("migrate");
    let page: Vec<Value> = fingerprint_records(records);
    let clean: Uuid = create_location(store, "orders", "test-admin")
        .await
        .expect("clean location");
    let cut: Uuid = create_location(store, "inventory", "test-admin")
        .await
        .expect("cut-off location");
    deliver(store, clean, &[page.as_slice()]).await;
    let batch: MetadataBatch = fingerprint_page(reader_session(store, cut).await, &page);
    let held = begin(store, TransactionMode::Write)
        .await
        .expect("hold the writer");
    let delivery = tokio::spawn({
        let (store, batch) = (store.clone(), batch.clone());
        async move { ingest_fingerprints(&store, (cut, "development"), &batch).await }
    });
    let stop = delivery.abort_handle();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let observer = tokio::spawn({
        let store = store.clone();
        async move {
            let transaction = begin(&store, TransactionMode::Write)
                .await
                .expect("observe");
            stop.abort();
            let (transaction, rows) = query(
                transaction,
                "SELECT COUNT(*) AS mirrored FROM sqb_warehouse_fingerprints WHERE location_id=$1",
                vec![Parameter::Id(cut)],
            )
            .await
            .expect("count");
            commit(transaction).await.expect("release");
            rows[0]["mirrored"].as_u64().expect("count")
        }
    });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    commit(held).await.expect("release the writer");
    let left: u64 = observer.await.expect("observer");
    let _ = delivery.await;
    let applied: bool = ingest_fingerprints(store, (cut, "development"), &batch)
        .await
        .expect("retry")
        .applied;
    let same: bool = mirrored(store, cut).await == mirrored(store, clean).await;
    close_test_store(fixture).await;
    Some((usize::try_from(left).expect("rows"), applied, same))
}

/// Deliver each non-empty page in turn to `location` in one reader session; whether the last one applied anything.
async fn deliver(store: &ControlStore, location: Uuid, pages: &[&[Value]]) -> bool {
    let session_id: Uuid = reader_session(store, location).await;
    let mut applied = false;
    for records in pages.iter().filter(|records| !records.is_empty()) {
        let batch: MetadataBatch = fingerprint_page(session_id, records);
        applied = ingest_fingerprints(store, (location, "development"), &batch)
            .await
            .expect("ingest")
            .applied;
    }
    applied
}

/// `location`'s mirrored fingerprints: source id and stored record, in source id order.
async fn mirrored(store: &ControlStore, location: Uuid) -> Vec<(String, String)> {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, rows) = query(
        transaction,
        "SELECT source_event_id, record_json, definition_text_hash FROM sqb_warehouse_fingerprints \
         WHERE location_id=$1 ORDER BY source_event_id",
        vec![Parameter::Id(location)],
    )
    .await
    .expect("mirrored fingerprints");
    commit(transaction).await.expect("close");
    rows.iter()
        .map(|row| {
            (
                row["source_event_id"]
                    .as_str()
                    .expect("source id")
                    .to_owned(),
                format!("{}|{}", row["record_json"], row["definition_text_hash"]),
            )
        })
        .collect()
}

/// The hash a location gives `record` as its typed `T`, the struct it reads and sends.
pub(crate) fn typed_hash<T: serde::de::DeserializeOwned + serde::Serialize>(
    record: &Value,
) -> String {
    record_hash(&serde_json::from_value::<T>(record.clone()).expect("typed record")).expect("hash")
}

/// A catalog relation of twelve integer columns in the `main` schema.
pub(crate) fn catalog_record() -> Value {
    let columns: Vec<Value> = (0..12)
        .map(|index| json!({"name": format!("column_{index}"), "data_type": "INTEGER"}))
        .collect();
    json!({"state_database": null, "state_schema": "main", "name": "orders",
        "relation_type": "BASE TABLE", "columns": columns})
}

/// What ingesting a page of `test_case`'s smaller and then its larger size cost on `backend`, each record made its own by its `distinct` field. The store stops a writer only over the statement budget, so a slow machine's wall-clock hold doesn't end the ingest the test measures.
pub(crate) async fn page_costs(
    backend: Backend,
    test_case: &IngestPageCostTestCase,
) -> Option<(PageCost, PageCost)> {
    let host = StoreHost {
        stop_over_budget: |writer| {
            writer.statements.load(std::sync::atomic::Ordering::Relaxed) > WRITER_STATEMENT_BUDGET
        },
        ..SQLBUILD_STORE_HOST
    };
    let fixture = open_test_store_with(backend, host).await?;
    let store = &fixture.store;
    let (location, session_id) = seed_target(store).await;
    let mut costs: Vec<PageCost> = Vec::new();
    for (page, size) in [test_case.sizes.0, test_case.sizes.1]
        .into_iter()
        .enumerate()
    {
        let records: Vec<Value> = (0..size)
            .map(|index| {
                let mut record = (test_case.record)();
                let base = record[test_case.distinct]
                    .as_str()
                    .unwrap_or("record")
                    .to_owned();
                record[test_case.distinct] = json!(format!("{base}-{page}-{index:05}"));
                record
            })
            .collect();
        let scan: Value = (test_case.scan)();
        let batch: MetadataBatch = serde_json::from_value(json!({"kind": test_case.kind,
            "session_id": session_id, "generation": 1, "records": records, "scan": scan}))
        .expect("batch");
        let counted = async {
            (test_case.ingest)(store, (location, "development"), &batch)
                .await
                .expect("ingest");
            PageCost {
                statements: STATEMENTS.with(Cell::get),
                turns: TRANSACTIONS.with(|begun| {
                    begun
                        .borrow()
                        .iter()
                        .filter(|mode| matches!(mode, TransactionMode::Write))
                        .count()
                }),
                hold: LONGEST_HOLD.with(Cell::get),
                hold_cpu: HOLD_CPU.with(Cell::get).1,
            }
        };
        costs.push(
            STATEMENTS
                .scope(
                    Cell::new(0),
                    TRANSACTIONS.scope(
                        RefCell::new(Vec::new()),
                        LONGEST_HOLD.scope(
                            Cell::new(std::time::Duration::ZERO),
                            HOLD_CPU.scope(Cell::new((None, None)), counted),
                        ),
                    ),
                )
                .await,
        );
    }
    close_test_store(fixture).await;
    let full = costs.pop()?;
    let small = costs.pop()?;
    Some((small, full))
}

/// The fixture record of a history kind.
pub(crate) fn history_record(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/duckshop/edge_cases/orchestration")
        .join(name);
    serde_json::from_str::<Value>(&std::fs::read_to_string(path).expect("fixture"))
        .expect("fixture JSON")["record"]
        .clone()
}

/// The record hashes the server holds in `record`'s namespace after its location delivered it once as `kind`.
pub(crate) async fn held_hashes(
    backend: Backend,
    (kind, record, ingest): (&str, Value, IngestPage),
) -> Option<Vec<String>> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    let (location, session_id) = seed_target(store).await;
    let scope = (location, "development");
    let namespace: WarehouseStateLocation = serde_json::from_value(
        json!({"database": record["state_database"], "schema": record["state_schema"]}),
    )
    .expect("namespace");
    ingest(store, scope, &plain_batch(session_id, kind, vec![record]))
        .await
        .expect("ingest");
    let held = hashes(store, scope, (session_id, kind, namespace), None).await;
    close_test_store(fixture).await;
    Some(held)
}

/// Four janitor events a to d delivered, b and d then stored as before record hashes; b sent again, a read after the first held hash, and c removed, which also removes d.
pub(crate) async fn reconciled_janitor_events(backend: Backend) -> Option<ReconcileOutcome> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    let (location, session_id) = seed_target(store).await;
    let scope = (location, "development");
    let namespace = WarehouseStateLocation {
        database: None,
        schema: "main".into(),
    };
    let reading = (session_id, "janitor_events", namespace.clone());
    let [a, b, c, d] = ["a", "b", "c", "d"].map(janitor_event);
    ingest_janitor_events(
        store,
        scope,
        &plain_batch(
            session_id,
            "janitor_events",
            vec![a, b.clone(), c.clone(), d],
        ),
    )
    .await
    .expect("deliver");
    restamp_hashes(store, location, (&["event-b", "event-d"], None)).await;
    let before = hashes(store, scope, reading.clone(), None).await;
    let refilled = ingest_janitor_events(
        store,
        scope,
        &plain_batch(session_id, "janitor_events", vec![b]),
    )
    .await
    .expect("send again")
    .applied;
    let after_refill = hashes(store, scope, reading.clone(), None).await;
    let after_first = hashes(store, scope, reading.clone(), after_refill.first().cloned()).await;
    let removed = remove_records(
        store,
        scope,
        &WarehouseRecordRemoval {
            session_id,
            generation: 1,
            location: namespace,
            kind: WarehouseHistoryKind::JanitorEvents,
            hashes: vec![typed_hash::<WarehouseJanitorRecord>(&c)],
            scan_id: Uuid::now_v7(),
        },
    )
    .await
    .expect("remove")
    .applied;
    let left = hashes(store, scope, reading, None).await;
    let rows = mirrored_rows(store, "sqb_warehouse_janitor_events").await;
    close_test_store(fixture).await;
    Some((
        before,
        refilled,
        after_refill,
        after_first,
        removed,
        left,
        rows,
    ))
}

/// Janitor events a and b delivered, then b holding a hash another release computed; b sent again in a reconciling scan, and that stale hash named for removal by the same scan: the hashes held and the rows left.
pub(crate) async fn skewed_janitor_events(backend: Backend) -> Option<(Vec<String>, u64)> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    let (location, session_id) = seed_target(store).await;
    let scope = (location, "development");
    let namespace = WarehouseStateLocation {
        database: None,
        schema: "main".into(),
    };
    let [a, b] = ["a", "b"].map(janitor_event);
    ingest_janitor_events(
        store,
        scope,
        &plain_batch(session_id, "janitor_events", vec![a, b.clone()]),
    )
    .await
    .expect("deliver");
    let stale: String = "f".repeat(32);
    restamp_hashes(store, location, (&["event-b"], Some(&stale))).await;
    let scan_id = Uuid::now_v7();
    let mut resent = plain_batch(session_id, "janitor_events", vec![b]);
    resent.scan = Some(MetadataScan {
        scan_id,
        location: namespace.clone(),
        complete: false,
        skipped_relations: Vec::new(),
    });
    ingest_janitor_events(store, scope, &resent)
        .await
        .expect("send again");
    remove_records(
        store,
        scope,
        &WarehouseRecordRemoval {
            session_id,
            generation: 1,
            location: namespace.clone(),
            kind: WarehouseHistoryKind::JanitorEvents,
            hashes: vec![stale],
            scan_id,
        },
    )
    .await
    .expect("remove");
    let held = hashes(
        store,
        scope,
        (session_id, "janitor_events", namespace),
        None,
    )
    .await;
    let rows = mirrored_rows(store, "sqb_warehouse_janitor_events").await;
    close_test_store(fixture).await;
    Some((held, rows))
}

/// A source freshness observation as its location reads it.
pub(crate) fn freshness_record() -> Value {
    json!({
        "event_id": "warehouse-observation-1",
        "state_database": null, "state_schema": "main", "source_name": "raw_orders",
        "target_database": null, "target_schema": "main", "target_name": "orders",
        "run_id": "external-command-1", "strategy": "max_column", "value_kind": "integer",
        "data_version": "18446744073709551617", "data_version_hash": "same-data-version",
        "observed_at": "2026-01-01T10:00:00Z",
    })
}

/// The janitor event fixture as event `name`.
pub(crate) fn janitor_event(name: &str) -> Value {
    let mut record = history_record("janitor_event_history.json");
    record["event_id"] = json!(format!("event-{name}"));
    record
}

/// A page of `records` of `kind` from the reader session, without a scan.
fn plain_batch(session_id: Uuid, kind: &str, records: Vec<Value>) -> MetadataBatch {
    serde_json::from_value(
        json!({"kind": kind, "session_id": session_id, "generation": 1, "records": records}),
    )
    .expect("batch")
}

/// One page of the hashes `kind`'s mirror holds in `namespace`, after `after`.
async fn hashes(
    store: &ControlStore,
    scope: (Uuid, &str),
    (session_id, kind, namespace): (Uuid, &str, WarehouseStateLocation),
    after: Option<String>,
) -> Vec<String> {
    read_record_hashes(
        store,
        scope,
        &WarehouseRecordHashRead {
            session_id,
            generation: 1,
            location: namespace,
            kind: serde_json::from_value(json!(kind)).expect("kind"),
            after,
        },
    )
    .await
    .expect("read hashes")
    .hashes
}

/// Store the named janitor events of the `main` schema with `hash`: none, as rows from before record hashes, or one another release computed.
async fn restamp_hashes(
    store: &ControlStore,
    location: Uuid,
    (names, hash): (&[&str], Option<&str>),
) {
    let ids: Vec<Parameter> = names
        .iter()
        .map(|name| {
            Parameter::Id(
                scoped_event_id(
                    (location, "development"),
                    (
                        None,
                        "main",
                        WarehouseHistoryKind::JanitorEvents
                            .source_table()
                            .expect("state table"),
                    ),
                    name,
                )
                .expect("event id"),
            )
        })
        .collect();
    let sql = format!(
        "UPDATE sqb_warehouse_janitor_events SET record_hash=$1 WHERE event_id IN ({})",
        Parameter::placeholders(2..=ids.len() + 1)
    );
    let parameters: Vec<Parameter> =
        std::iter::once(Parameter::OptionalText(hash.map(str::to_owned)))
            .chain(ids)
            .collect();
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(transaction, &sql, parameters).await.expect("restamp");
    commit(transaction).await.expect("commit");
}

/// The rows `table` holds.
async fn mirrored_rows(store: &ControlStore, table: &str) -> u64 {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT COUNT(*) AS records FROM {table}"),
        Vec::new(),
    )
    .await
    .expect("count");
    commit(transaction).await.expect("commit");
    rows[0]["records"].as_u64().expect("count")
}

/// No scan, as pages of every kind but the catalog carry.
pub(crate) fn no_scan() -> Value {
    Value::Null
}

/// An unfinished scan of the `main` schema, as a catalog page carries.
pub(crate) fn main_schema_scan() -> Value {
    json!({"scan_id": Uuid::now_v7(), "location": {"database": null, "schema": "main"}, "complete": false})
}

/// Move `id` of `name` out of `schema`, recorded in `main`.
pub(crate) fn move_record(id: &str, (name, schema): (&str, &str)) -> Value {
    let mut record = history_record("migration_history.json");
    record["event_id"] = json!(id);
    record["origin_schema"] = json!(schema);
    record["origin_name"] = json!(name);
    record
}

/// Step `id`, of type `event_type`, of move `move_id`'s old-name view of `name` in `schema`.
pub(crate) fn view_step(
    (id, move_id): (&str, &str),
    (name, schema): (&str, &str),
    event_type: &str,
) -> Value {
    let mut record = history_record("old_name_history.json");
    record["event_id"] = json!(id);
    record["migration_event_id"] = json!(move_id);
    record["event_type"] = json!(event_type);
    record["old_schema"] = json!(schema);
    record["old_name"] = json!(name);
    record
}

/// A generation-1 history batch of `kind` holding `records`.
pub(crate) fn history_batch(session_id: Uuid, kind: &str, records: Vec<Value>) -> MetadataBatch {
    serde_json::from_value(
        json!({"kind": kind, "session_id": session_id, "generation": 1, "records": records}),
    )
    .expect("batch")
}

/// The sorted move and step ids the server answers for `namespace`, after two moves out of `legacy` and one out of `staging`.
pub(crate) async fn compatibility_answer(
    backend: Backend,
    namespace: &str,
) -> Option<(Vec<String>, Vec<String>)> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    let (location, session_id) = seed_target(store).await;
    let scope = (location, "development");
    let moves = vec![
        move_record("move-orders", ("orders", "legacy")),
        move_record("move-customers", ("customers", "legacy")),
        move_record("move-staging-orders", ("orders", "staging")),
    ];
    let steps = vec![
        view_step(
            ("view-orders-required", "move-orders"),
            ("orders", "legacy"),
            "required",
        ),
        view_step(
            ("view-orders-created", "move-orders"),
            ("orders", "legacy"),
            "created",
        ),
        view_step(
            ("view-customers-required", "move-customers"),
            ("customers", "LEGACY"),
            "required",
        ),
        view_step(
            ("view-staging-orders", "move-staging-orders"),
            ("orders", "staging"),
            "required",
        ),
    ];
    ingest_migrations(
        store,
        scope,
        &history_batch(session_id, "migrations", moves),
    )
    .await
    .expect("moves");
    ingest_old_name_views(
        store,
        scope,
        &history_batch(session_id, "old_name_views", steps),
    )
    .await
    .expect("steps");
    let views = read_compatibility_views(
        store,
        scope,
        &CompatibilityViewsRead {
            session_id,
            generation: 1,
            location: WarehouseStateLocation {
                database: None,
                schema: namespace.into(),
            },
        },
    )
    .await
    .expect("compatibility views");
    let mut moves: Vec<String> = views.migrations.into_iter().map(|m| m.event_id).collect();
    let mut steps: Vec<String> = views
        .old_name_views
        .into_iter()
        .map(|s| s.event_id)
        .collect();
    moves.sort();
    steps.sort();
    close_test_store(fixture).await;
    Some((moves, steps))
}
