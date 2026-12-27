//! Warehouse imports, atomic requests and durable receipt cursors run against both real stores.

use crate::declarations::models::TriggerRecord;
use crate::sensors::models::SensorDefinition;
use std::cell::Cell;
use std::time::Duration;

use chrono::{FixedOffset, TimeDelta};
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use crate::runs::main::listings::list_runs::list_runs;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::sensors::tests::helpers::snapshot;
use crate::sensors::tests::helpers::{DRAIN_TICKS, complete_starting_job, drain_sensor};
use crate::sensors::tests::test_types::SensorTestCase;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotNode;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::warehouse_metadata::main::ingest::ingest_source_freshness::ingest_source_freshness;
use crate::warehouse_metadata::models::{
    MetadataBatch, MetadataScan, WarehouseFreshnessRecord, WarehouseHistoryKind,
    WarehouseStateLocation,
};
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::testing::STATEMENTS;

/// Store statements a drain of the stale-source fixture issues at most, measured at 10,558 on SQLite and 10,566 on PostgreSQL; one more statement per source lookup makes about 19,000.
const DRAIN_STATEMENTS_AT_MOST: usize = 11_000;
/// Store statements completing one tick over the imported sources issues at most, measured at 30 on SQLite and PostgreSQL for 104 sources; one lookup per source makes at least 134.
const PAGE_STATEMENTS_AT_MOST: usize = 40;

#[test]
fn given_imported_source_versions_when_consuming_then_late_facts_queue_once_and_rebuilds_do_not_repeat()
 {
    let test_cases = [
        SensorTestCase {
            description: "SQLite source versions",
            backend: Backend::Sqlite,
            expected_runs: 2,
        },
        SensorTestCase {
            description: "PostgreSQL source versions",
            backend: Backend::Postgres,
            expected_runs: 2,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required store");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            migrate_store(store).await.expect("warm migration");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let mut input = snapshot(location);
            input.nodes.insert(
                "source:raw_orders".into(),
                SnapshotNode {
                    kind: "source".into(),
                    definition: json!({"name": "raw_orders", "database": null, "schema": "main", "table": "raw_orders"}),
                    raw_sql: None,
                    compiled_sql: None,
                    python_source: None,
                },
            );
            input.documents.insert(
                "triggers".into(),
                json!({"orders_changed": {
                    "description": "Refresh orders after source data changes.", "function": "start_orders", "code_hash": "v1", "timeout_seconds": 60,
                    "when": {"kind": "source_new_data", "selection": ["source:raw_orders"]},
                    "minimum_interval_seconds": 1
                }}),
            );
            publish_snapshot(store, &input)
                .await
                .expect("publish source sensor");
            let session_id = Uuid::now_v7();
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
            .expect("registered reader");
            let fixture_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../benchmarks/duckshop/edge_cases/orchestration/source_data_sensor.json");
            let data: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(fixture_path).expect("DuckShop source sensor"),
            )
            .expect("synthetic source versions");
            let mut records: Vec<WarehouseFreshnessRecord> = Vec::new();
            for index in 0..data["source_rows"].as_u64().expect("row count") {
                let mut record = data["record"].clone();
                record["event_id"] = json!(format!("orders-source-{index:03}"));
                records.push(
                    serde_json::from_value::<WarehouseFreshnessRecord>(record).expect("record"),
                );
            }
            for index in data["null_indices"].as_array().expect("null observations") {
                let record = &mut records[index.as_u64().expect("index") as usize];
                record.data_version = None;
                record.data_version_hash = "orders-null".into();
            }
            records[data["unselected_index"].as_u64().expect("index") as usize].source_name =
                "raw_products".into();
            let receipt_fault = TransactionFault {
                description: "source receipt rollback",
                table: "sqb_warehouse_freshness",
                operation: "INSERT",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT, 'injected source receipt failure')",
                postgres_body: "RAISE EXCEPTION 'injected source receipt failure'",
            };
            install_fault(store, &receipt_fault).await;
            assert!(
                ingest_source_freshness(
                    store,
                    (location, "development"),
                    &MetadataBatch {
                        kind: WarehouseHistoryKind::SourceFreshness,
                        session_id,
                        generation: 1,
                        records: records[..1].iter().map(|record| json!(record)).collect(),
                        scan: None,
                        last_page: false,
                    }
                )
                .await
                .is_err()
            );
            remove_fault(store, &receipt_fault).await;
            let (transaction, stored) = query(
                begin(store, TransactionMode::Read)
                    .await
                    .expect("observation read"),
                "SELECT COUNT(*) AS count FROM sqb_warehouse_freshness",
                vec![],
            )
            .await
            .expect("rolled back observations");
            commit(transaction).await.expect("finish read");
            assert_eq!(stored[0]["count"], 0);
            for page in records.chunks(100) {
                let batch = MetadataBatch {
                    kind: WarehouseHistoryKind::SourceFreshness,
                    session_id,
                    generation: 1,
                    records: page.iter().map(|record| json!(record)).collect(),
                    scan: None,
                    last_page: false,
                };
                assert!(
                    ingest_source_freshness(store, (location, "development"), &batch)
                        .await
                        .expect("import")
                        .applied
                );
                assert!(
                    !ingest_source_freshness(store, (location, "development"), &batch)
                        .await
                        .expect("exact retry")
                        .applied
                );
            }
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .remove(0);
            let pending = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("evaluation")
            .expect("due");
            let fault = TransactionFault {
                description: "source cursor rollback",
                table: "sqb_trigger_state",
                operation: "UPDATE",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT, 'injected source cursor failure')",
                postgres_body: "RAISE EXCEPTION 'injected source cursor failure'",
            };
            install_fault(store, &fault).await;
            assert!(
                complete_starting_job(store, &lease, &pending)
                    .await
                    .is_err()
            );
            remove_fault(store, &fault).await;
            assert!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("rollback")
                    .runs
                    .is_empty()
            );
            assert_eq!(
                begin_sensor_evaluation::<SensorDefinition>(
                    store,
                    &lease,
                    (trigger.trigger_id, None)
                )
                .await
                .expect("retry"),
                Some(pending.clone())
            );
            let (started, page_statements) = STATEMENTS
                .scope(Cell::new(0), async {
                    let started = complete_starting_job(store, &lease, &pending)
                        .await
                        .expect("complete");
                    (started, STATEMENTS.with(Cell::get))
                })
                .await;
            assert_eq!(started, 1);
            assert!(
                page_statements <= PAGE_STATEMENTS_AT_MOST,
                "{}: completing the retried tick issued {page_statements} store statements for {} sources; a source page must not read each source",
                test_case.description,
                records.len()
            );
            assert_eq!(
                complete_starting_job(store, &lease, &pending)
                    .await
                    .expect("lost acknowledgement retry"),
                0
            );
            assert_eq!(
                drain_sensor(store, &lease, trigger.trigger_id).await,
                0,
                "unchanged source versions"
            );
            let mut late = data["record"].as_object().expect("record").clone();
            late.extend(
                data["late_record"]
                    .as_object()
                    .expect("late source observation")
                    .clone(),
            );
            let batch = MetadataBatch {
                kind: WarehouseHistoryKind::SourceFreshness,
                session_id,
                generation: 1,
                records: vec![json!(late)],
                scan: None,
                last_page: false,
            };
            ingest_source_freshness(store, (location, "development"), &batch)
                .await
                .expect("late commit");
            assert_eq!(
                drain_sensor(store, &lease, trigger.trigger_id).await,
                1,
                "late warehouse time must not skip new receipt"
            );
            let (transaction, _) = query(
                begin(store, TransactionMode::Write)
                    .await
                    .expect("re-ingested observations"),
                "DELETE FROM sqb_warehouse_freshness",
                vec![],
            )
            .await
            .expect("clear observations");
            commit(transaction)
                .await
                .expect("clear observations committed");
            for page in records.chunks(100) {
                ingest_source_freshness(
                    store,
                    (location, "development"),
                    &MetadataBatch {
                        kind: WarehouseHistoryKind::SourceFreshness,
                        session_id,
                        generation: 1,
                        records: page.iter().map(|record| json!(record)).collect(),
                        scan: None,
                        last_page: false,
                    },
                )
                .await
                .expect("re-ingest observations");
            }
            ingest_source_freshness(store, (location, "development"), &batch)
                .await
                .expect("rebuild late fact");
            assert_eq!(
                drain_sensor(store, &lease, trigger.trigger_id).await,
                0,
                "re-ingesting the same observations changes no version"
            );
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("queued requests")
                    .runs
                    .len(),
                test_case.expected_runs,
                "{}",
                test_case.description
            );
            let mut sensor = input.documents["triggers"]["orders_changed"].clone();
            for status in ["paused", "running"] {
                input.generation += 1;
                sensor["default_status"] = json!(status);
                let mut triggers = json!({});
                for index in 0..16 {
                    triggers[format!("orders_{index}")] = sensor.clone();
                }
                input.documents.insert("triggers".into(), triggers);
                publish_snapshot(store, &input)
                    .await
                    .expect("deploy source sensors together");
            }
            let sensors = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("resumed sensors");
            assert_eq!(sensors.len(), 16);
            for sensor in sensors {
                assert!(
                    begin_sensor_evaluation::<SensorDefinition>(
                        store,
                        &lease,
                        (sensor.trigger_id, None)
                    )
                    .await
                    .expect("check the single selected source")
                    .is_none(),
                    "every sensor skips the current source version"
                );
            }
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_source_version_that_returns_after_a_complete_scan_prunes_history_when_consuming_then_each_change_queues_one_run()
 {
    let test_cases = [
        SensorTestCase {
            description: "SQLite returning source version",
            backend: Backend::Sqlite,
            expected_runs: 3,
        },
        SensorTestCase {
            description: "PostgreSQL returning source version",
            backend: Backend::Postgres,
            expected_runs: 3,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required store");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let mut input = snapshot(location);
            input.nodes.insert(
                "source:raw_orders".into(),
                SnapshotNode {
                    kind: "source".into(),
                    definition: json!({"name": "raw_orders", "database": null, "schema": "main", "table": "raw_orders"}),
                    raw_sql: None,
                    compiled_sql: None,
                    python_source: None,
                },
            );
            input.documents.insert(
                "triggers".into(),
                json!({"orders_changed": {
                    "description": "Refresh orders after source data changes.", "function": "start_orders", "code_hash": "v1", "timeout_seconds": 60,
                    "when": {"kind": "source_new_data", "selection": ["source:raw_orders"]},
                    "minimum_interval_seconds": 1
                }}),
            );
            publish_snapshot(store, &input)
                .await
                .expect("publish source sensor");
            let session_id = Uuid::now_v7();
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
            .expect("registered reader");
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../benchmarks/duckshop/edge_cases/orchestration/source_version_returns.json",
            );
            let data: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).expect("DuckShop case"))
                    .expect("synthetic source versions");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .remove(0);
            let steps = data["observations"]
                .as_array()
                .expect("observations")
                .iter()
                .zip(data["expected_runs_after_each"].as_array().expect("runs"));
            for (observation, expected) in steps {
                let mut record = data["record"].as_object().expect("record").clone();
                record.extend(observation.as_object().expect("observation").clone());
                let complete = record.remove("complete_scan").expect("scan flag");
                let scan = complete.as_bool().expect("flag").then(|| MetadataScan {
                    scan_id: Uuid::now_v7(),
                    location: WarehouseStateLocation {
                        database: None,
                        schema: "main".into(),
                    },
                    complete: true,
                    skipped_relations: Vec::new(),
                });
                ingest_source_freshness(
                    store,
                    (location, "development"),
                    &MetadataBatch {
                        kind: WarehouseHistoryKind::SourceFreshness,
                        session_id,
                        generation: 1,
                        records: vec![json!(record)],
                        scan,
                        last_page: false,
                    },
                )
                .await
                .expect("ingest observation");
                drain_sensor(store, &lease, trigger.trigger_id).await;
                assert_eq!(
                    list_runs(store, (location, "development"), 100)
                        .await
                        .expect("runs")
                        .runs
                        .len() as u64,
                    expected.as_u64().expect("run count"),
                    "{}: {observation}",
                    test_case.description
                );
            }
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("runs")
                    .runs
                    .len(),
                test_case.expected_runs,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_timestamp_observations_when_age_crosses_the_boundary_then_scoped_pages_queue_each_version_once()
 {
    let test_cases = [
        SensorTestCase {
            description: "SQLite timestamp age",
            backend: Backend::Sqlite,
            expected_runs: 4,
        },
        SensorTestCase {
            description: "PostgreSQL timestamp age",
            backend: Backend::Postgres,
            expected_runs: 4,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required store");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            migrate_store(store).await.expect("warm migration");
            let data: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
                    "../../benchmarks/duckshop/edge_cases/orchestration/source_stale_sensor.json",
                ))
                .expect("DuckShop stale-source fixture"),
            )
            .expect("fixture");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let mut input = snapshot(location);
            let keys: Vec<String> = (0..data["source_count"].as_u64().expect("source count"))
                .map(|index| format!("source:raw_orders_{index:03}"))
                .collect();
            for key in &keys {
                input.nodes.insert(
                    key.clone(),
                    SnapshotNode {
                        kind: "source".into(),
                        definition: data["source_definitions"].get(key).cloned().unwrap_or_else(
                            || json!({"database": null, "schema": "main", "table": "raw_orders"}),
                        ),
                        raw_sql: None,
                        compiled_sql: None,
                        python_source: None,
                    },
                );
            }
            input.documents.insert("triggers".into(), json!({"stale_orders": {
                "description": "Refresh stale timestamp sources", "function": "start_orders", "code_hash": "v1", "timeout_seconds": 60,
                "when": {"kind": "source_stale", "selection": keys, "after_seconds": data["after_seconds"]},
                "minimum_interval_seconds": 1
            }}));
            publish_snapshot(store, &input).await.expect("publish");
            let session_id = Uuid::now_v7();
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
            .expect("registered reader");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .remove(0);
            let base = chrono::Utc::now();
            let mut records = Vec::new();
            for (ordinal, case) in data["cases"].as_array().expect("cases").iter().enumerate() {
                let index = case["index"].as_u64().expect("index");
                let instant = base - TimeDelta::seconds(case["age_seconds"].as_i64().expect("age"));
                let version = case["data_version"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        instant
                            .with_timezone(
                                &FixedOffset::east_opt(
                                    case["offset_seconds"].as_i64().unwrap_or(0) as i32,
                                )
                                .expect("offset"),
                            )
                            .format(case["format"].as_str().unwrap_or("%Y-%m-%dT%H:%M:%S%.f%:z"))
                            .to_string()
                    });
                let record = WarehouseFreshnessRecord {
                    event_id: Some(format!("stale-source-{ordinal:03}")),
                    state_database: None,
                    state_schema: "main".into(),
                    source_name: format!("raw_orders_{index:03}"),
                    target_database: case["target_database"].as_str().map(str::to_owned),
                    target_schema: Some(case["target_schema"].as_str().unwrap_or("main").into()),
                    target_name: Some(case["target_name"].as_str().unwrap_or("raw_orders").into()),
                    run_id: "external-orders".into(),
                    strategy: "max_column".into(),
                    value_kind: case["value_kind"].as_str().unwrap_or("timestamp").into(),
                    data_version: (!case["null"].as_bool().unwrap_or(false)).then_some(version),
                    data_version_hash: format!("orders-version-{index}"),
                    observed_at: base
                        + TimeDelta::microseconds(
                            case["observed_offset_microseconds"].as_i64().unwrap_or(0),
                        ),
                };
                records.push(record);
            }
            let batch = MetadataBatch {
                kind: WarehouseHistoryKind::SourceFreshness,
                session_id,
                generation: 1,
                records: records.iter().map(|record| json!(record)).collect(),
                scan: None,
                last_page: false,
            };
            ingest_source_freshness(store, (location, "development"), &batch)
                .await
                .expect("store observations");
            let fault = TransactionFault {
                description: "stale cursor rollback",
                table: "sqb_trigger_state",
                operation: "UPDATE",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT, 'injected stale cursor failure')",
                postgres_body: "RAISE EXCEPTION 'injected stale cursor failure'",
            };
            let first = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("evaluation")
            .expect("a stale version is an event");
            install_fault(store, &fault).await;
            assert!(complete_starting_job(store, &lease, &first).await.is_err());
            remove_fault(store, &fault).await;
            assert!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("rollback")
                    .runs
                    .is_empty()
            );
            let first_tick = STATEMENTS
                .scope(Cell::new(0), async {
                    complete_starting_job(store, &lease, &first)
                        .await
                        .expect("complete");
                    STATEMENTS.with(Cell::get)
                })
                .await;
            let drained = STATEMENTS
                .scope(Cell::new(0), async {
                    drain_sensor(store, &lease, trigger.trigger_id).await;
                    STATEMENTS.with(Cell::get)
                })
                .await;
            let sources = keys.len();
            assert!(
                first_tick < sources,
                "{}: the first tick issued {first_tick} store statements for {sources} sources; it must not read each source",
                test_case.description
            );
            assert!(
                drained <= DRAIN_STATEMENTS_AT_MOST,
                "{}: draining issued {drained} store statements over {DRAIN_TICKS} ticks; a source page costs one lookup per source",
                test_case.description
            );
            let pages = data["later_pages"].as_array().expect("page outcomes");
            let final_runs = pages.last().map_or(1, |page| {
                page["expected_runs"].as_u64().expect("run count") as usize
            });
            let soon = list_runs(store, (location, "development"), 100)
                .await
                .expect("queued runs")
                .runs
                .len();
            assert!(
                soon == final_runs - 1
                    || (soon == final_runs && chrono::Utc::now() - base >= TimeDelta::seconds(1)),
                "{}: strict age threshold and current source binding; the version 59 seconds old isn't stale yet ({soon} runs)",
                test_case.description
            );
            tokio::time::sleep(Duration::from_secs(2)).await;
            drain_sensor(store, &lease, trigger.trigger_id).await;
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("queued runs")
                    .runs
                    .len(),
                final_runs,
                "{}: two seconds later it is, and each version starts one run",
                test_case.description
            );
            let (transaction, _) = query(
                begin(store, TransactionMode::Write)
                    .await
                    .expect("clear observations"),
                "DELETE FROM sqb_warehouse_freshness",
                vec![],
            )
            .await
            .expect("delete observations");
            commit(transaction).await.expect("commit clear");
            ingest_source_freshness(store, (location, "development"), &batch)
                .await
                .expect("re-ingest observations");
            drain_sensor(store, &lease, trigger.trigger_id).await;
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("deduplicated requests")
                    .runs
                    .len(),
                test_case.expected_runs,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
