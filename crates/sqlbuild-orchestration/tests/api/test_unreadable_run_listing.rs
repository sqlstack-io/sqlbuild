//! Over HTTP, a run listing names a row it can't read beside the runs it reads, and both listing endpoints declare that body.

use chrono::Utc;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::tests::helpers::{read_json, start_api, stop_api};
use crate::api::tests::test_types::UnreadableRunListingTestCase;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::{request, request_runs, snapshot};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_an_unreadable_run_row_when_a_location_lists_its_runs_over_http_then_the_body_names_it_beside_the_readable_runs()
 {
    let test_cases = [
        UnreadableRunListingTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_runs: vec![json!(Uuid::from_u128(2)), json!(Uuid::from_u128(1))],
            expected_unreadable: (json!(Uuid::from_u128(3)), json!("missing field `kind`")),
            expected_schema: json!({"$ref": "#/components/schemas/RunListing"}),
        },
        UnreadableRunListingTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_runs: vec![json!(Uuid::from_u128(2)), json!(Uuid::from_u128(1))],
            expected_unreadable: (json!(Uuid::from_u128(3)), json!("missing field `kind`")),
            expected_schema: json!({"$ref": "#/components/schemas/RunListing"}),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location_id = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let published = publish_snapshot(store, &snapshot(location_id))
                .await
                .expect("snapshot");
            let requests: Vec<_> = (1..=3)
                .map(|id| request((location_id, published.snapshot_id), id, 1, &["orders"]))
                .collect();
            request_runs(store, &requests).await;
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET request_json='{}', status='success' WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(3))],
            )
            .await
            .expect("end run 3 with a stored request no release reads");
            commit(transaction).await.expect("commit");
            let audit = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let token = issue_token(
                store,
                &audit,
                CredentialScope::Location { location_id },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("location credential");
            let api = start_api(store).await;
            let client = client_builder().build().expect("HTTP client");

            let body = read_json(
                &client,
                (
                    &format!(
                        "{}/api/locations/{location_id}/targets/development/runs",
                        api.url
                    ),
                    &token.bearer,
                ),
            )
            .await;
            let openapi: Value = client
                .get(format!("{}/api/openapi.json", api.url))
                .send()
                .await
                .expect("OpenAPI")
                .json()
                .await
                .expect("OpenAPI JSON");
            let marker = &body["unreadable"][0];

            assert_eq!(
                (
                    body["runs"]
                        .as_array()
                        .expect("runs")
                        .iter()
                        .map(|run| run["run_id"].clone())
                        .collect::<Vec<_>>(),
                    body["unreadable"].as_array().map(Vec::len),
                    (marker["run_id"].clone(), marker["error"].clone()),
                    marker["queued_at"]
                        .as_str()
                        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
                        .is_some(),
                    [
                        "/api/locations/{location_id}/targets/{target}/runs",
                        "/api/control/locations/{location_id}/targets/{target}/runs",
                    ]
                    .map(|path| {
                        openapi["paths"][path]["get"]["responses"]["200"]["content"]
                            ["application/json"]["schema"]
                            .clone()
                    }),
                ),
                (
                    test_case.expected_runs,
                    Some(1),
                    test_case.expected_unreadable,
                    true,
                    [test_case.expected_schema.clone(), test_case.expected_schema,],
                ),
                "{}: the readable runs, one marker with its run, queue time and error, and the declared body of both listings",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
