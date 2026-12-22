//! A run's page follows a run with one read: its events and statements, and its output for a person who may view the evidence.

use reqwest::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::models::ServerFacts;
use crate::api::tests::denials_helpers::person_send;
use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::authorization::tests::role_helpers::{assign, role_fixture};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::run_output::tests::helpers::{batch, claimed_run_in, output_store, segment};
use crate::run_output::tests::test_types::OutputFollowTestCase;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::models::IssuedSession;
use dagnet_server::api::models::{ApiAuthentication, HumanLogin};
use dagnet_server::run_output::main::publish_output_batch::publish_output_batch;
use dagnet_server::run_output::models::OutputStream;

#[test]
fn given_a_printing_run_when_its_page_follows_it_then_one_read_brings_events_statements_and_output_the_person_may_see()
 {
    let test_cases = [
        OutputFollowTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_tail: ["line 1", "line 2", "line 3"],
        },
        OutputFollowTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_tail: ["line 1", "line 2", "line 3"],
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
            // The people's roles came with the location's first snapshot.
            let claim = claimed_run_in(store, (roles.location_id, 2)).await;
            assign(
                store,
                (&roles.context, &roles.administrator),
                RoleAssignmentRequest {
                    principal_id: roles.member_id,
                    role: BuiltinRole::Viewer.into(),
                    location_id: Some(roles.location_id),
                    target: Some("development".into()),
                    revoke: false,
                },
            )
            .await;
            let folder = tempfile::tempdir().expect("output folder");
            let output = output_store(store, folder.path(), None);
            publish_output_batch::<crate::api::models::ServerFacts>(
                store,
                &output,
                (claim.request.run_id, claim.claim_id),
                batch(
                    0,
                    vec![segment(
                        Some("model:orders"),
                        OutputStream::Stdout,
                        "line 1\nline 2\nline 3\n",
                    )],
                ),
            )
            .await
            .expect("batch");
            let authentication = || ApiAuthentication {
                login: HumanLogin::Password("https://control.example.com".into()),
                ..ApiAuthentication::default()
            };
            let api = start_api_with_facts(
                store,
                authentication(),
                ServerFacts {
                    output: Some(output),
                    ..ServerFacts::default()
                },
            )
            .await;
            let keepless =
                start_api_with_facts(store, authentication(), ServerFacts::default()).await;
            let client = client_builder().build().expect("HTTP client");
            let run_path = |url: &str, run_id: Uuid| {
                format!(
                    "{url}/api/control/locations/{}/targets/development/runs/{run_id}",
                    roles.location_id
                )
            };
            let read = async |person: &IssuedSession, path: String| {
                let response =
                    person_send(&client, (&path, &person.bearer, &person.csrf), None).await;
                let status = response.status();
                (
                    status,
                    response.json::<Value>().await.unwrap_or(Value::Null),
                )
            };
            let follow = async |url: &str, person: &IssuedSession, query: &str| {
                read(
                    person,
                    format!("{}/follow?{query}", run_path(url, claim.request.run_id)),
                )
                .await
            };
            let texts = |answer: &Value| -> Vec<String> {
                answer["output"]["page"]["rows"]
                    .as_array()
                    .expect("rows")
                    .iter()
                    .map(|row| row["line"]["text"].as_str().expect("line").to_owned())
                    .collect()
            };

            let (status, whole) = follow(&api.url, &roles.administrator, "output=true").await;
            assert_eq!(status, StatusCode::OK, "{}: {whole}", test_case.description);
            assert_eq!(
                (whole["output"]["state"].clone(), texts(&whole)),
                (
                    json!("read"),
                    test_case.expected_tail.map(str::to_owned).to_vec()
                ),
                "{}: the last lines when no line is given",
                test_case.description
            );
            assert_eq!(
                whole["output"]["index"]["line_count"],
                json!(3),
                "with the run's output index"
            );
            let path = run_path(&api.url, claim.request.run_id);
            for (part, own) in [
                ("events", format!("{path}/events")),
                ("statements", format!("{path}/statements")),
            ] {
                assert_eq!(
                    whole[part],
                    read(&roles.administrator, own).await.1,
                    "{}: the {part} its own read lists",
                    test_case.description
                );
            }
            let (_, since) =
                follow(&api.url, &roles.administrator, "output=true&output_from=3").await;
            assert_eq!(
                texts(&since),
                vec!["line 3".to_owned()],
                "lines on from the one given"
            );

            let (status, member) = follow(&api.url, &roles.member, "output=true").await;
            assert_eq!(
                (status, member["output"].clone()),
                (StatusCode::OK, json!({"state": "refused"})),
                "{}: a viewer, who may see the run but not its evidence, still follows its events",
                test_case.description
            );
            assert_eq!(
                follow(&api.url, &roles.administrator, "").await.1["output"],
                json!({"state": "not_asked"})
            );
            assert_eq!(
                follow(&keepless.url, &roles.administrator, "output=true")
                    .await
                    .1["output"],
                json!({"state": "not_kept"}),
                "a server that keeps no output says so"
            );
            assert_eq!(
                read(
                    &roles.administrator,
                    format!("{}/follow", run_path(&api.url, Uuid::now_v7()))
                )
                .await
                .0,
                StatusCode::NOT_FOUND
            );
            stop_api(api).await;
            stop_api(keepless).await;
            close_test_store(fixture).await;
        });
    }
}
