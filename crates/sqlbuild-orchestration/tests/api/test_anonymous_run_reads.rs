//! Run lists, run details and run logs take requests without credentials only while `[server.anonymous_run_reads]` is on, with output and error text only under view.evidence; credentials are still checked, and every other route still signs in.

use serde_json::Value;

use crate::api::models::ServerFacts;
use crate::api::tests::anonymous_republish_helpers::{anonymous_statuses, served_location};
use crate::api::tests::anonymous_run_reads_helpers::{
    authentication, no_credentials, read_as, session_cookie,
};
use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::api::tests::test_types::{
    AnonymousRouteTestCase, AnonymousRunReadsCredentialsTestCase, AnonymousRunReadsTestCase,
};
use crate::authorization::tests::role_helpers::role_fixture;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::run_output::tests::helpers::{batch, claimed_run_in, output_store, segment};
use crate::runs::tests::helpers::rows;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::models::AnonymousRunReads;
use dagnet_server::run_output::main::publish_output_batch::publish_output_batch;
use dagnet_server::run_output::models::OutputStream;

const OPENED: AnonymousRunReads = AnonymousRunReads {
    enabled: true,
    evidence: false,
};
const OPENED_WITH_EVIDENCE: AnonymousRunReads = AnonymousRunReads {
    enabled: true,
    evidence: true,
};

#[test]
fn given_the_anonymous_run_reads_setting_when_runs_and_logs_are_read_then_each_reader_gets_what_the_setting_or_their_role_allows()
 {
    let test_cases = [
        AnonymousRunReadsTestCase {
            description: "off, with an administrator's session",
            settings: AnonymousRunReads::default(),
            credentials: session_cookie,
            expected_reads: ((200, 200, 200, 200), true, &["line 1", "line 2"]),
        },
        AnonymousRunReadsTestCase {
            description: "off, without credentials",
            settings: AnonymousRunReads::default(),
            credentials: no_credentials,
            expected_reads: ((401, 401, 401, 401), false, &[]),
        },
        AnonymousRunReadsTestCase {
            description: "on with view.runs only, without credentials, output and errors still need them",
            settings: OPENED,
            credentials: no_credentials,
            expected_reads: ((200, 200, 401, 401), true, &[]),
        },
        AnonymousRunReadsTestCase {
            description: "on with view.evidence, without credentials",
            settings: OPENED_WITH_EVIDENCE,
            credentials: no_credentials,
            expected_reads: ((200, 200, 200, 200), true, &["line 1", "line 2"]),
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Sqlite).await.expect("store");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let claim = claimed_run_in(store, (roles.location_id, 2)).await;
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
                        "line 1\nline 2\n",
                    )],
                ),
            )
            .await
            .expect("batch");
            let facts = ServerFacts {
                output: Some(output),
                anonymous_run_reads: test_case.settings,
                ..ServerFacts::default()
            };
            let api = start_api_with_facts(store, authentication(), facts).await;
            let base = format!(
                "{}/api/control/locations/{}/targets/development/runs",
                api.url, roles.location_id
            );
            let run_id = claim.request.run_id;
            let headers = (test_case.credentials)(&roles.administrator);
            let read = async |url: String| {
                let response = read_as(&url, &headers).await;
                (
                    response.status().as_u16(),
                    response.json::<Value>().await.unwrap_or(Value::Null),
                )
            };
            let (listed, listing) = read(base.clone()).await;
            let (paged, page_listing) = read(format!("{base}/page")).await;
            let ids = |listing: &Value| -> Vec<String> {
                listing["runs"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|run| run["run_id"].as_str().map(str::to_owned))
                    .collect()
            };
            assert_eq!(
                (paged, ids(&page_listing)),
                (listed, ids(&listing)),
                "{}: the runs page answers as the run list does",
                test_case.description
            );
            let (family, _) = read(format!("{base}/{run_id}/family")).await;
            let (lines, page) = read(format!("{base}/{run_id}/output/lines?tail=true")).await;
            let (error, _) = read(format!("{base}/{run_id}/nodes/orders/error")).await;
            let listed_ids: Vec<&str> = listing["runs"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter_map(|run| run["run_id"].as_str())
                .collect();
            let texts: Vec<&str> = page["rows"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter_map(|row| row["line"]["text"].as_str())
                .collect();
            assert_eq!(
                (
                    (listed, family, lines, error),
                    listed_ids.contains(&run_id.to_string().as_str()),
                    texts.as_slice()
                ),
                test_case.expected_reads,
                "{}",
                test_case.description
            );
            let nil_actors = rows(
                store,
                "SELECT COUNT(*) AS n FROM sqb_security_audit WHERE actor LIKE '%00000000-0000-0000-0000-000000000000%'",
                vec![],
            )
            .await;
            assert_eq!(
                nil_actors[0]["n"].as_i64(),
                Some(0),
                "{}: a read without credentials is audited as anonymous, never as a person",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_anonymous_run_reads_are_on_when_a_read_carries_bad_credentials_then_they_are_still_refused()
 {
    let test_cases = [
        AnonymousRunReadsCredentialsTestCase {
            description: "an unknown service key",
            header: ("authorization", "Bearer sqbk_unknown"),
            expected_statuses: (200, 401),
        },
        AnonymousRunReadsCredentialsTestCase {
            description: "a revoked or made-up CLI session",
            header: ("authorization", "Session made-up"),
            expected_statuses: (200, 401),
        },
        AnonymousRunReadsCredentialsTestCase {
            description: "a made-up session cookie",
            header: ("cookie", "__Host-sqb-session=made-up"),
            expected_statuses: (200, 401),
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Sqlite).await.expect("store");
            let store = &fixture.store;
            let location = served_location(store).await;
            let facts = ServerFacts {
                anonymous_run_reads: OPENED_WITH_EVIDENCE,
                ..ServerFacts::default()
            };
            let api = start_api_with_facts(store, authentication(), facts).await;
            let url = format!(
                "{}/api/control/locations/{location}/targets/development/runs",
                api.url
            );
            let anonymous = read_as(&url, &[]).await.status().as_u16();
            let header = (test_case.header.0, test_case.header.1.to_owned());
            let credentialed = read_as(&url, &[header]).await.status().as_u16();
            assert_eq!(
                (anonymous, credentialed),
                test_case.expected_statuses,
                "{}",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_anonymous_run_reads_are_on_when_any_documented_route_is_called_without_credentials_then_only_the_run_read_routes_answer_differently()
 {
    let test_cases = [AnonymousRouteTestCase {
        description: "every route the API documents",
        expected_opened: &[
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/runs",
            ),
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/runs/page",
            ),
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/family",
            ),
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/nodes",
            ),
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/nodes/{node_key}/error",
            ),
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/lines",
            ),
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/root-failures",
            ),
        ],
    }];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Sqlite).await.expect("store");
            let store = &fixture.store;
            let location = served_location(store).await;
            let api = start_api_with_facts(store, authentication(), ServerFacts::default()).await;
            let closed = anonymous_statuses(&api.url, location).await;
            stop_api(api).await;
            let facts = ServerFacts {
                anonymous_run_reads: OPENED_WITH_EVIDENCE,
                ..ServerFacts::default()
            };
            let api = start_api_with_facts(store, authentication(), facts).await;
            let opened = anonymous_statuses(&api.url, location).await;
            stop_api(api).await;
            let changed: Vec<(&str, &str)> = closed
                .iter()
                .filter(|(route, status)| opened.get(*route) != Some(*status))
                .map(|((method, path), _)| (method.as_str(), path.as_str()))
                .collect();
            let refused_when_closed: Vec<u16> = changed
                .iter()
                .map(|(method, path)| closed[&((*method).to_owned(), (*path).to_owned())])
                .collect();
            assert_eq!(
                (changed.as_slice(), refused_when_closed),
                (
                    test_case.expected_opened,
                    vec![401; test_case.expected_opened.len()]
                ),
                "{}: {} routes checked",
                test_case.description,
                closed.len()
            );
            close_test_store(fixture).await;
        });
    }
}
