use serde_json::json;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::rows;
use crate::scheduler::tests::contracts::ticks::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::tests::helpers::{snapshot_contract, sqlite_failed_publish_and_schema_floor};
use crate::snapshots::tests::test_types::{
    RecoveryTestCase, SnapshotTestCase, UnknownKindTestCase,
};
use crate::store_migrations::main::migrate_store::migrate_store;

#[test]
fn given_control_store_when_snapshots_publish_then_generations_sources_and_changes_are_consistent()
{
    let test_cases = [
        SnapshotTestCase {
            description: "SQLite snapshot publication",
            backend: Backend::Sqlite,
            expected_generation: 7,
        },
        SnapshotTestCase {
            description: "PostgreSQL snapshot publication",
            backend: Backend::Postgres,
            expected_generation: 7,
        },
    ];
    for test_case in test_cases {
        let Some(observed) = run(snapshot_contract(test_case.backend)) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_generation,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_sqlite_when_a_publish_fails_then_last_good_snapshot_survives_and_schema_drift_is_rejected()
{
    let test_cases = [RecoveryTestCase {
        description: "atomic rollback and recovery",
        expected_generation: 2,
    }];
    for test_case in test_cases {
        let observed = run(sqlite_failed_publish_and_schema_floor());
        assert_eq!(
            observed, test_case.expected_generation,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_document_kind_sqlbuild_does_not_register_when_publishing_then_the_snapshot_is_refused() {
    let test_cases = [
        UnknownKindTestCase {
            description: "SQLite store",
            backend: Backend::Sqlite,
            document: "warehouses",
            expected_refusal: ("unknown snapshot document warehouses", 0),
        },
        UnknownKindTestCase {
            description: "PostgreSQL store",
            backend: Backend::Postgres,
            document: "warehouses",
            expected_refusal: ("unknown snapshot document warehouses", 0),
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
            let mut input = snapshot(location);
            input
                .documents
                .insert(test_case.document.into(), json!({"orders": {}}));

            let error = publish_snapshot(store, &input)
                .await
                .expect_err("refuse the unknown document")
                .to_string();
            let stored = rows(store, "SELECT snapshot_id FROM sqb_snapshots", vec![]).await;

            assert_eq!(
                (error.contains(test_case.expected_refusal.0), stored.len()),
                (true, test_case.expected_refusal.1),
                "{}: {error}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
