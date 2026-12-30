//! The runs page answers with the run list's runs for one location and counts only that location's active and queued runs, while a second location also has runs; its counts follow the child and requester filters, and it refuses two node keys.

use serde_json::Value;
use uuid::Uuid;

use crate::api::models::ServerFacts;
use crate::api::tests::anonymous_run_reads_helpers::{authentication, read_as, session_cookie};
use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::api::tests::test_types::{RunPageFilterTestCase, RunPageTestCase};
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

/// `query` as the UI sends it in `?query=`, percent-encoded.
fn page_query(query: &Value) -> String {
    query
        .to_string()
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[test]
fn given_child_runs_and_two_requesters_when_reading_runs_pages_then_counts_follow_the_filter_and_two_node_keys_are_refused()
 {
    let test_cases = [
        RunPageFilterTestCase {
            description: "SQLite",
            backend: crate::control_store::tests::store_test_types::Backend::Sqlite,
        },
        RunPageFilterTestCase {
            description: "PostgreSQL",
            backend: crate::control_store::tests::store_test_types::Backend::Postgres,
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
            let member: String = format!("principal:{}", roles.member_id);
            let mut published = snapshot(roles.location_id);
            published.generation = 2;
            let published = publish_snapshot(store, &published).await.expect("snapshot");
            let at = (roles.location_id, published.snapshot_id);
            // Run 1 is the member's and queued, run 2 runs with run 4 as its queued child, which the member asked for, and run 3 failed.
            let mut requests = vec![
                request(at, 1, 1, &["orders"]),
                request(at, 2, 1, &["orders"]),
                request(at, 3, 1, &["orders"]),
                request(at, 4, 1, &["orders"]),
            ];
            requests[0].requested_by.clone_from(&member);
            requests[3].requested_by.clone_from(&member);
            requests[3].parent_run_id = Some(Uuid::from_u128(2));
            requests[3].root_run_id = Uuid::from_u128(2);
            request_runs(store, &requests).await;
            let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
            for (id, status) in [(2, "running"), (3, "failed")] {
                (transaction, _) = query(
                    transaction,
                    "UPDATE sqb_runs SET status=$1 WHERE run_id=$2",
                    vec![
                        Parameter::Text(status.into()),
                        Parameter::Id(Uuid::from_u128(id)),
                    ],
                )
                .await
                .expect("set status");
            }
            commit(transaction).await.expect("commit");
            let api = start_api_with_facts(store, authentication(), ServerFacts::default()).await;
            let page_url = |query: Value| {
                format!(
                    "{}/api/control/locations/{}/targets/development/runs/page?query={}",
                    api.url,
                    roles.location_id,
                    page_query(&query)
                )
            };
            let headers = session_cookie(&roles.administrator);
            let read = async |query: Value| -> (u16, Value) {
                let response = read_as(&page_url(query), &headers).await;
                let status: u16 = response.status().as_u16();
                (status, response.json().await.unwrap_or(Value::Null))
            };
            let counts = |body: &Value| serde_json::json!({"active": body["counts"]["active"], "queued": body["counts"]["queued"]});
            let ids = |body: &Value| -> Vec<String> {
                body["runs"]
                    .as_array()
                    .map(|runs| {
                        runs.iter()
                            .map(|run| run["run_id"].as_str().unwrap_or_default().to_owned())
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let member_id: String = roles.member_id.to_string();
            let mut answers: Vec<(&str, u16, Value)> = Vec::new();
            for (name, query) in [
                ("top level", serde_json::json!({})),
                (
                    "with children",
                    serde_json::json!({"includeChildren": true}),
                ),
                (
                    "the member by name, with children",
                    serde_json::json!({"includeChildren": true, "filter": {"requestedBy": ["support-person"]}}),
                ),
                (
                    "the member by id, with children",
                    serde_json::json!({"includeChildren": true, "filter": {"requestedBy": [member_id]}}),
                ),
                (
                    "someone else",
                    serde_json::json!({"includeChildren": true, "filter": {"requestedBy": ["someone else"]}}),
                ),
            ] {
                let (status, body) = read(query).await;
                answers.push((name, status, counts(&body)));
            }
            let (_, children) = read(serde_json::json!({"parentRunId": Uuid::from_u128(2)})).await;
            let (refused, _) =
                read(serde_json::json!({"filter": {"nodeKeys": ["orders", "customers"]}})).await;

            assert_eq!(
                (answers, ids(&children), refused),
                (
                    vec![
                        (
                            "top level",
                            200,
                            serde_json::json!({"active": 2, "queued": 1})
                        ),
                        (
                            "with children",
                            200,
                            serde_json::json!({"active": 3, "queued": 2})
                        ),
                        (
                            "the member by name, with children",
                            200,
                            serde_json::json!({"active": 2, "queued": 2})
                        ),
                        (
                            "the member by id, with children",
                            200,
                            serde_json::json!({"active": 2, "queued": 2})
                        ),
                        (
                            "someone else",
                            200,
                            serde_json::json!({"active": 0, "queued": 0})
                        ),
                    ],
                    vec![Uuid::from_u128(4).to_string()],
                    400,
                ),
                "{}: active and queued counts per filter, the parent's page holds its child, and two node keys are refused",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
