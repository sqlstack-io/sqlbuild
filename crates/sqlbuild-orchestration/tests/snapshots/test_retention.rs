//! Snapshot GC keeps the newest generations and every referenced snapshot, and collects content.

use crate::declarations::models::TriggerRecord;
use chrono::TimeDelta;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::{request, request_run};
use crate::scheduler::tests::contracts::ticks::helpers::snapshot;
use crate::snapshots::main::publication::prune_snapshots::prune_snapshots;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::current_snapshot::current_snapshot;
use crate::snapshots::models::{SnapshotNode, SnapshotRetention};
use crate::snapshots::tests::helpers::{
    collection_turn_steps, retained_snapshot_state, retention_counts,
};
use crate::snapshots::tests::test_types::{
    SnapshotCollectionCostTestCase, SnapshotFilesKeptTestCase, SnapshotRetentionTestCase,
    UnchangedNodeRetentionTestCase,
};
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::warehouse_metadata::main::ingest::prune_state_history::prune_state_history;
use crate::warehouse_metadata::models::StateHistoryRetention;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::runs::main::history::snapshot_files_kept::snapshot_files_kept;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::Parameter;

#[test]
fn given_twelve_snapshots_when_collected_then_ten_newest_and_run_referenced_snapshots_survive() {
    let test_cases = [
        SnapshotRetentionTestCase {
            description: "SQLite keeps ten newest plus the run-pinned first generation",
            backend: Backend::Sqlite,
            expected_generations: &[1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        },
        SnapshotRetentionTestCase {
            description: "PostgreSQL keeps ten newest plus the run-pinned first generation",
            backend: Backend::Postgres,
            expected_generations: &[1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        },
    ];
    for test_case in test_cases {
        run(async {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../benchmarks/duckshop/edge_cases/orchestration/snapshot_retention.json");
            let case: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).expect("snapshot fixture"))
                    .expect("snapshot case");
            let setting = |name: &str| {
                SnapshotRetention::count(
                    u16::try_from(case[name].as_u64().expect("count")).expect("u16"),
                )
                .expect("retention")
            };
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let generation_input = |generation: i64| {
                let mut input = snapshot(location);
                input.generation = generation;
                let node = input.nodes.get_mut("orders").expect("orders node");
                node.raw_sql = Some(format!("select {generation} as order_id"));
                node.compiled_sql = node.raw_sql.clone();
                node.definition = json!({"materialization": "table", "revision": generation});
                input
            };
            let first = publish_snapshot(store, &generation_input(1))
                .await
                .expect("publish first");
            assert!(
                request_run(
                    store,
                    &request((location, first.snapshot_id), 1, 0, &["orders"])
                )
                .await
                .expect("pinned run")
            );
            for generation in 2..=case["publications"].as_i64().expect("publications") {
                publish_snapshot(store, &generation_input(generation))
                    .await
                    .expect("publish");
            }
            let triggers = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers before collection");
            assert_eq!(retention_counts(store).await, (12, 0));
            assert_eq!(
                prune_snapshots(store, setting("keep"))
                    .await
                    .expect("collect") as u64,
                case["expected_collected"].as_u64().expect("collected")
            );
            assert_eq!(
                retained_snapshot_state(store, location).await,
                test_case.expected_generations,
                "{}",
                test_case.description
            );
            assert_eq!(
                retention_counts(store).await,
                (11, 0),
                "the expired snapshot's text goes with it"
            );
            assert_eq!(
                prune_snapshots(store, setting("keep"))
                    .await
                    .expect("idempotent"),
                0
            );
            assert!(SnapshotRetention::count(0).is_err());
            assert_eq!(
                prune_snapshots(store, setting("shorter_keep"))
                    .await
                    .expect("shorter retention"),
                9
            );
            assert_eq!(
                serde_json::json!(retained_snapshot_state(store, location).await),
                case["expected_after_shorter"]
            );
            assert_eq!(retention_counts(store).await.1, 0);
            assert_eq!(
                list_triggers::<TriggerRecord>(store, location, "development")
                    .await
                    .expect("triggers after collection"),
                triggers,
                "collection never changes live trigger state"
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_old_snapshots_when_reading_kept_file_copies_then_current_and_used_ones_stay_until_their_days_pass()
 {
    let test_cases = [
        SnapshotFilesKeptTestCase {
            description: "SQLite keeps the current snapshot and the one a queued run uses",
            backend: Backend::Sqlite,
            run_ended_days_ago: None,
            expected_generations: &[1, 3],
        },
        SnapshotFilesKeptTestCase {
            description: "PostgreSQL keeps the current snapshot and the one a queued run uses",
            backend: Backend::Postgres,
            run_ended_days_ago: None,
            expected_generations: &[1, 3],
        },
        SnapshotFilesKeptTestCase {
            description: "a run that ended within the days keeps its snapshot",
            backend: Backend::Sqlite,
            run_ended_days_ago: Some(6),
            expected_generations: &[1, 3],
        },
        SnapshotFilesKeptTestCase {
            description: "a run that ended before the days no longer keeps its snapshot",
            backend: Backend::Sqlite,
            run_ended_days_ago: Some(8),
            expected_generations: &[3],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let generation_input = |generation: i64| {
                let mut input = snapshot(location);
                input.generation = generation;
                let node = input.nodes.get_mut("orders").expect("orders node");
                node.raw_sql = Some(format!("select {generation} as order_id"));
                node.compiled_sql = node.raw_sql.clone();
                input
            };
            let mut snapshots: Vec<Uuid> = Vec::new();
            for generation in 1..=3 {
                let published = publish_snapshot(store, &generation_input(generation))
                    .await
                    .expect("publish");
                snapshots.push(published.snapshot_id);
                let queued: bool = generation != 1
                    || request_run(
                        store,
                        &request((location, published.snapshot_id), 1, 0, &["orders"]),
                    )
                    .await
                    .expect("run on the first snapshot");
                assert!(queued, "{}", test_case.description);
            }
            let ended_days_ago: Option<i64> = test_case.run_ended_days_ago;
            write(store, |transaction| async move {
                let published = transaction.now - TimeDelta::days(30);
                let ended = ended_days_ago.map(|days| transaction.now - TimeDelta::days(days));
                let (transaction, _) = query(
                    transaction,
                    "UPDATE sqb_snapshots SET published_at=$1 WHERE location_id=$2",
                    vec![Parameter::Time(published), Parameter::Id(location)],
                )
                .await?;
                query(
                    transaction,
                    "UPDATE sqb_runs SET ended_at=$1, status=CASE WHEN $1 IS NULL THEN status ELSE 'success' END WHERE run_id=$2",
                    vec![Parameter::OptionalTime(ended), Parameter::Id(Uuid::from_u128(1))],
                )
                .await
            })
            .await
            .expect("date the snapshots and the run");

            let kept = snapshot_files_kept(store, location, 7).await.expect("kept");

            let generations: Vec<i64> = (1..=3)
                .zip(&snapshots)
                .filter(|(_, snapshot_id)| kept.contains(snapshot_id))
                .map(|(generation, _)| generation)
                .collect();
            assert_eq!(
                generations, test_case.expected_generations,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_300_or_1200_old_snapshots_when_collecting_then_no_collection_writer_turn_costs_more_on_the_larger_store()
 {
    let test_cases = [SnapshotCollectionCostTestCase {
        description: "SQLite keeping the newest ten",
        snapshots: (300, 1200),
        expected_most_growth_percent: 125,
        expected_kept: 10,
    }];
    for test_case in test_cases {
        let ((few, few_kept), (many, many_kept)) = run(async {
            (
                collection_turn_steps(test_case.snapshots.0).await,
                collection_turn_steps(test_case.snapshots.1).await,
            )
        });
        assert_eq!(
            (few_kept, many_kept),
            (test_case.expected_kept, test_case.expected_kept),
            "{}: each store keeps only the newest",
            test_case.description
        );
        let growth = many * 100 / few.max(1);
        assert!(
            growth <= test_case.expected_most_growth_percent,
            "{}: the costliest collection turn took {many} VM steps with {} snapshots and {few} with {}, {growth}%",
            test_case.description,
            test_case.snapshots.1,
            test_case.snapshots.0
        );
    }
}

#[test]
fn given_a_node_unchanged_since_an_older_snapshot_when_that_snapshot_is_collected_then_the_current_one_still_reads_it_whole()
 {
    let test_cases = [
        UnchangedNodeRetentionTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_unchanged_node_whole: true,
        },
        UnchangedNodeRetentionTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_unchanged_node_whole: true,
        },
    ];
    for test_case in test_cases {
        run(async {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../benchmarks/duckshop/edge_cases/orchestration/unchanged_node_republish.json",
            );
            let case: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).expect("edge case"))
                    .expect("edge case JSON");
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let unchanged_key = case["unchanged_node"].as_str().expect("node");
            let unchanged_sql = case["customers_sql"].as_str().expect("sql");
            let unchanged = SnapshotNode {
                kind: "model".into(),
                definition: json!({"materialization": "view"}),
                raw_sql: Some(unchanged_sql.into()),
                compiled_sql: Some(unchanged_sql.into()),
                python_source: None,
            };
            let generation_input = |generation: i64| {
                let mut input = snapshot(location);
                input.generation = generation;
                let node = input.nodes.get_mut("orders").expect("orders node");
                node.raw_sql = Some(format!("select {generation} as order_id"));
                node.compiled_sql = node.raw_sql.clone();
                input.nodes.insert(unchanged_key.into(), unchanged.clone());
                input
            };
            for generation in 1..=2 {
                publish_snapshot(store, &generation_input(generation))
                    .await
                    .expect("publish");
            }
            let keep = SnapshotRetention::count(
                u16::try_from(case["keep"].as_u64().expect("keep")).expect("u16"),
            )
            .expect("retention");
            prune_snapshots(store, keep).await.expect("collect");
            prune_state_history(store, StateHistoryRetention::versions(1).expect("one"))
                .await
                .expect("prune state history");
            let current = current_snapshot(store, location, "development")
                .await
                .expect("read")
                .expect("current snapshot");
            assert_eq!(
                (
                    json!(retained_snapshot_state(store, location).await),
                    current.nodes.get(unchanged_key) == Some(&unchanged),
                    json!(retention_counts(store).await.1),
                ),
                (
                    case["expected_generations"].clone(),
                    test_case.expected_unchanged_node_whole,
                    case["expected_unreferenced_texts"].clone(),
                ),
                "{}: the collected snapshot's shared definition and SQL stay with the snapshot still using them",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
