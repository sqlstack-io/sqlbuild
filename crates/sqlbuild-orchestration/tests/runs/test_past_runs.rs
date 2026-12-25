use crate::runs::models::SqlRunHost;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::_helpers::requests::past_runs::read_past_runs;
use crate::runs::models::{PastRunResults, RunWindow};
use crate::runs::tests::claim_helpers::{publish_audit_results, succeed};
use crate::runs::tests::helpers::{insert_check, queue, request, set_node_status, snapshot};
use crate::runs::tests::test_types::{
    IgnoredAuditFailuresTestCase, PastRunLookupTestCase, PastRunSettingsTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::TransactionMode;

const FIRST: u128 = 0x01a1_d3b9_0000_7000_8000_0000_0000_0001;
const SECOND: u128 = 0x01a1_d3b9_0000_7000_8000_0000_0000_0002;
const THIRD: u128 = 0x01a1_d3c0_0000_7000_8000_0000_0000_0003;

#[test]
fn given_runs_when_run_selectors_name_them_then_full_ids_and_unique_prefixes_read_their_results() {
    let test_cases = [
        PastRunLookupTestCase {
            description: "SQLite: a full ID and a unique 8-character prefix each name their run, with what it selected, failed and skipped, and no audit it didn't run",
            backend: Backend::Sqlite,
            ids: &["01a1d3b9-0000-7000-8000-000000000001", "01a1d3c0"],
            expected_runs: Ok(vec![
                (
                    "01a1d3b9-0000-7000-8000-000000000001",
                    FIRST,
                    [&["customers", "orders"], &["orders"], &["customers"]],
                ),
                ("01a1d3c0", THIRD, [&["customers", "orders"], &[], &[]]),
            ]),
        },
        PastRunLookupTestCase {
            description: "SQLite: an ambiguous prefix lists the runs it matches",
            backend: Backend::Sqlite,
            ids: &["01a1d3b9"],
            expected_runs: Err(
                "run ID '01a1d3b9' is ambiguous: it starts 01a1d3b9-0000-7000-8000-000000000001, 01a1d3b9-0000-7000-8000-000000000002; give more of the ID",
            ),
        },
        PastRunLookupTestCase {
            description: "SQLite: a prefix shorter than 8 characters is refused",
            backend: Backend::Sqlite,
            ids: &["01a1d3c"],
            expected_runs: Err(
                "run ID '01a1d3c' is too short: give the full ID or at least 8 characters of it",
            ),
        },
        PastRunLookupTestCase {
            description: "SQLite: an ID no run has is refused",
            backend: Backend::Sqlite,
            ids: &["ffffffff"],
            expected_runs: Err("no run 'ffffffff' in this location and target"),
        },
        PastRunLookupTestCase {
            description: "PostgreSQL: a full ID and a unique 8-character prefix each name their run, with what it selected, failed and skipped, and no audit it didn't run",
            backend: Backend::Postgres,
            ids: &["01a1d3b9-0000-7000-8000-000000000001", "01a1d3c0"],
            expected_runs: Ok(vec![
                (
                    "01a1d3b9-0000-7000-8000-000000000001",
                    FIRST,
                    [&["customers", "orders"], &["orders"], &["customers"]],
                ),
                ("01a1d3c0", THIRD, [&["customers", "orders"], &[], &[]]),
            ]),
        },
        PastRunLookupTestCase {
            description: "PostgreSQL: an ambiguous prefix lists the runs it matches",
            backend: Backend::Postgres,
            ids: &["01a1d3b9"],
            expected_runs: Err(
                "run ID '01a1d3b9' is ambiguous: it starts 01a1d3b9-0000-7000-8000-000000000001, 01a1d3b9-0000-7000-8000-000000000002; give more of the ID",
            ),
        },
        PastRunLookupTestCase {
            description: "PostgreSQL: a prefix shorter than 8 characters is refused",
            backend: Backend::Postgres,
            ids: &["01a1d3c"],
            expected_runs: Err(
                "run ID '01a1d3c' is too short: give the full ID or at least 8 characters of it",
            ),
        },
        PastRunLookupTestCase {
            description: "PostgreSQL: an ID no run has is refused",
            backend: Backend::Postgres,
            ids: &["ffffffff"],
            expected_runs: Err("no run 'ffffffff' in this location and target"),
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            for id in [FIRST, SECOND, THIRD] {
                queue(
                    store,
                    &request(
                        (location, published.snapshot_id),
                        id,
                        1,
                        &["customers", "orders"],
                    ),
                )
                .await;
            }
            set_node_status(store, (Uuid::from_u128(FIRST), "orders"), "failed").await;
            set_node_status(store, (Uuid::from_u128(FIRST), "customers"), "skipped").await;
            insert_check(
                store,
                (Uuid::from_u128(FIRST), "audit:orders_have_payments"),
                "not_run",
            )
            .await;
            let ids: BTreeSet<String> = test_case.ids.iter().map(|id| (*id).to_owned()).collect();
            let transaction = begin(store, TransactionMode::Read).await.expect("read");
            let (transaction, past) = read_past_runs(transaction, (location, "development"), &ids)
                .await
                .expect("read past runs");
            commit(transaction).await.expect("commit");
            let keys = |keys: &[&str]| keys.iter().map(|key| (*key).to_owned()).collect();
            assert_eq!(
                past,
                test_case
                    .expected_runs
                    .clone()
                    .map(|runs| runs
                        .into_iter()
                        .map(|(id, run_id, [selected, failed, skipped])| (
                            id.to_owned(),
                            PastRunResults {
                                run_id: Uuid::from_u128(run_id),
                                selected: keys(selected),
                                failed: keys(failed),
                                skipped: keys(skipped),
                                ..Default::default()
                            }
                        ))
                        .collect())
                    .map_err(str::to_owned),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_run_with_cursor_flags_when_read_then_its_window_replaces_them_in_the_settings_it_carries()
 {
    let windowed = Some(RunWindow::Integer { start: 1, end: 9 });
    let test_cases = [
        PastRunSettingsTestCase {
            description: "SQLite: the window's cursors replace the stale cursor flag",
            backend: Backend::Sqlite,
            window: windowed.clone(),
            expected_settings: r#"{"end_cursor_int":"9","start_cursor_int":"1","warehouse":"BIG"}"#,
        },
        PastRunSettingsTestCase {
            description: "SQLite: a run without a window keeps its cursor flags",
            backend: Backend::Sqlite,
            window: None,
            expected_settings: r#"{"start_cursor_ts":"2026-01-01","warehouse":"BIG"}"#,
        },
        PastRunSettingsTestCase {
            description: "PostgreSQL: the window's cursors replace the stale cursor flag",
            backend: Backend::Postgres,
            window: windowed,
            expected_settings: r#"{"end_cursor_int":"9","start_cursor_int":"1","warehouse":"BIG"}"#,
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let mut launched = request((location, published.snapshot_id), FIRST, 1, &["orders"]);
            launched.settings = BTreeMap::from([
                ("start_cursor_ts".into(), json!("2026-01-01")),
                ("warehouse".into(), json!("BIG")),
            ]);
            launched.window = test_case.window.clone();
            queue(store, &launched).await;
            let ids = BTreeSet::from(["01a1d3b9-0000-7000-8000-000000000001".to_owned()]);
            let transaction = begin(store, TransactionMode::Read).await.expect("read");
            let (transaction, past) = read_past_runs(transaction, (location, "development"), &ids)
                .await
                .expect("read past runs");
            commit(transaction).await.expect("commit");
            let settings = past
                .expect("the run is found")
                .into_values()
                .map(|run| serde_json::to_string(&run.settings).expect("settings JSON"))
                .collect::<Vec<_>>();
            assert_eq!(
                settings,
                vec![test_case.expected_settings.to_owned()],
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_ignored_audit_failures_when_failed_names_the_run_then_only_failures_it_did_not_ignore_are_failed()
 {
    let test_cases = [
        IgnoredAuditFailuresTestCase {
            description: "SQLite: the ignored not_null check on orders is left out; the failed model, the unique check and not_null on customers stay",
            backend: Backend::Sqlite,
            audits: &[("not_null", true)],
            expected_failed: &[
                "audit:not_null:model:customers:customer_id",
                "audit:unique:model:orders:order_id",
                "customers",
            ],
        },
        IgnoredAuditFailuresTestCase {
            description: "SQLite: a warning is no ignored failure, so every failed check stays",
            backend: Backend::Sqlite,
            audits: &[("not_null", false)],
            expected_failed: &[
                "audit:not_null:model:customers:customer_id",
                "audit:not_null:model:orders:order_id",
                "audit:unique:model:orders:order_id",
                "customers",
            ],
        },
        IgnoredAuditFailuresTestCase {
            description: "PostgreSQL: the ignored not_null check on orders is left out; the failed model, the unique check and not_null on customers stay",
            backend: Backend::Postgres,
            audits: &[("not_null", true)],
            expected_failed: &[
                "audit:not_null:model:customers:customer_id",
                "audit:unique:model:orders:order_id",
                "customers",
            ],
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let run_id = Uuid::from_u128(FIRST);
            queue(
                store,
                &request(
                    (location, published.snapshot_id),
                    FIRST,
                    1,
                    &["customers", "orders"],
                ),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("claimable");
            let audits: Vec<(String, bool)> = test_case
                .audits
                .iter()
                .map(|(audit, ignored)| ((*audit).to_owned(), *ignored))
                .collect();
            publish_audit_results(store, &claim, &audits).await;
            succeed(store, &claim).await;
            set_node_status(store, (run_id, "customers"), "failed").await;
            for check in [
                "audit:not_null:model:orders:order_id",
                "audit:unique:model:orders:order_id",
                "audit:not_null:model:customers:customer_id",
            ] {
                insert_check(store, (run_id, check), "failed").await;
            }
            let transaction = begin(store, TransactionMode::Read).await.expect("read");
            let ids = BTreeSet::from([run_id.to_string()]);
            let (transaction, past) = read_past_runs(transaction, (location, "development"), &ids)
                .await
                .expect("read past runs");
            commit(transaction).await.expect("commit");
            let failed = past
                .expect("the run")
                .remove(&run_id.to_string())
                .expect("its results")
                .failed;
            assert_eq!(
                failed,
                test_case
                    .expected_failed
                    .iter()
                    .map(|key| (*key).to_owned())
                    .collect(),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
