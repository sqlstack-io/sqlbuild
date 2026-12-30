//! The runs page answers with the run list's runs for one location and counts only that location's active and queued runs, while a second location also has runs.

use serde_json::Value;
use uuid::Uuid;

use crate::api::tests::anonymous_run_reads_helpers::{authentication, read_as, session_cookie};
use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::api::tests::test_types::RunPageTestCase;
use crate::api::models::ServerFacts;
use crate::authorization::tests::location_helpers::create_location;
use crate::authorization::tests::role_helpers::role_fixture;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::runs::tests::helpers::{request, request_runs, snapshot};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_runs_in_two_locations_when_one_location_reads_its_runs_page_then_it_lists_the_run_lists_runs_and_counts_only_its_own()
 {
    let test_cases = [
        RunPageTestCase {
            description: "SQLite",
            backend: crate::control_store::tests::store_test_types::Backend::Sqlite,
            expected_counts: (3, 3, 3),
        },
        RunPageTestCase {
            description: "PostgreSQL",
            backend: crate::control_store::tests::store_test_types::Backend::Postgres,
            expected_counts: (3, 3, 3),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let other = create_location(store, "inventory", "orders-admin")
                .await
                .expect("second location");
            for (location, ids) in [(roles.location_id, 1..=4), (other, 101..=102)] {
                let mut published = snapshot(location);
                published.generation = 2;
                let published = publish_snapshot(store, &published).await.expect("snapshot");
                let requests: Vec<_> = ids
                    .map(|id| request((location, published.snapshot_id), id, 1, &["orders"]))
                    .collect();
                request_runs(store, &requests).await;
            }
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET status='success' WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(4))],
            )
            .await
            .expect("end run 4");
            commit(transaction).await.expect("commit");
            let api = start_api_with_facts(store, authentication(), ServerFacts::default()).await;
            let base = format!(
                "{}/api/control/locations/{}/targets/development/runs",
                api.url, roles.location_id
            );
            let headers = session_cookie(&roles.administrator);
            let read = async |url: String| -> Value {
                let response = read_as(&url, &headers).await;
                assert_eq!(response.status().as_u16(), 200, "{url}");
                response.json().await.expect("JSON")
            };
            let listing = read(base.clone()).await;
            let page = read(format!("{base}/page")).await;
            let ids = |body: &Value| -> Vec<Value> {
                body["runs"]
                    .as_array()
                    .expect("runs")
                    .iter()
                    .map(|run| run["run_id"].clone())
                    .collect()
            };

            assert_eq!(
                (
                    ids(&page),
                    ids(&page).len(),
                    (
                        page["counts"]["active"].as_u64(),
                        page["counts"]["queued"].as_u64(),
                        page["counts"]["queue"].as_u64(),
                    ),
                    page["next_cursor"].is_null(),
                ),
                (
                    ids(&listing),
                    4,
                    (
                        Some(test_case.expected_counts.0),
                        Some(test_case.expected_counts.1),
                        Some(test_case.expected_counts.2),
                    ),
                    true,
                ),
                "{}: the run list's four runs, and active, queued and queue counts of this location only",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
