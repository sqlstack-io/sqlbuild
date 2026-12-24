//! The server refuses a location or worker running another SQLBuild release, or one too old to name it, before it can claim work, and the location's health says why until it checks in again.

use crate::runs::models::SqlRunHost;
use chrono::{Duration, Utc};
use serde_json::Value;
use uuid::Uuid;

use crate::api::tests::helpers::{start_api, stop_api};
use crate::api::tests::test_types::ReleaseHandshakeTestCase;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::health::read_person_location_health::read_person_location_health;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::work::request_location_work::request_location_work;
use crate::platform::models::{
    LocationHealth, LocationHealthReport, LocationWork, LocationWorkRequest,
};
use crate::runs::tests::helpers::{queue, request, rows, snapshot};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::models::ServerPoolCaps;
use dagnet_server::platform::models::{LocationWorkPoll, LocationWorkScope};
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_store::store::models::Parameter;

/// The release unit tests run as, on both sides.
const SERVER_RELEASE: &str = "0.0.0-test";

#[test]
fn given_a_location_and_a_worker_when_they_name_another_release_or_none_then_the_server_refuses_them_before_any_work_is_claimed_and_the_location_health_says_why()
 {
    let older = "this location runs SQLBuild 0.330.0 and the server runs SQLBuild 0.0.0-test; run the same SQLBuild version on both";
    let unnamed = "this location runs an older SQLBuild that doesn't name its version and the server runs SQLBuild 0.0.0-test; run the same SQLBuild version on both";
    let test_cases = [
        ReleaseHandshakeTestCase {
            description: "SQLite: the server's own release claims the work",
            backend: Backend::Sqlite,
            sent: Some(SERVER_RELEASE),
            expected_poll: (200, None, None, true),
            expected_worker_status: 200,
            expected_refusal_shown: false,
        },
        ReleaseHandshakeTestCase {
            description: "SQLite: an older release is refused and claims nothing",
            backend: Backend::Sqlite,
            sent: Some("0.330.0"),
            expected_poll: (409, Some("release_mismatch"), Some(older), false),
            expected_worker_status: 409,
            expected_refusal_shown: true,
        },
        ReleaseHandshakeTestCase {
            description: "SQLite: a release that names no version is refused and claims nothing",
            backend: Backend::Sqlite,
            sent: None,
            expected_poll: (409, Some("release_mismatch"), Some(unnamed), false),
            expected_worker_status: 409,
            expected_refusal_shown: true,
        },
        ReleaseHandshakeTestCase {
            description: "PostgreSQL: the server's own release claims the work",
            backend: Backend::Postgres,
            sent: Some(SERVER_RELEASE),
            expected_poll: (200, None, None, true),
            expected_worker_status: 200,
            expected_refusal_shown: false,
        },
        ReleaseHandshakeTestCase {
            description: "PostgreSQL: an older release is refused and claims nothing",
            backend: Backend::Postgres,
            sent: Some("0.330.0"),
            expected_poll: (409, Some("release_mismatch"), Some(older), false),
            expected_worker_status: 409,
            expected_refusal_shown: true,
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location_id = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let input = snapshot(location_id);
            let publication = publish_snapshot(store, &input).await.expect("publish");
            let snapshot_id = publication.snapshot_id;
            queue(
                store,
                &request((location_id, snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("acquire")
                .expect("leader");
            let claim = claim_next_run::<SqlRunHost>(
                store,
                &lease,
                &std::collections::BTreeMap::new(),
                None,
            )
            .await
            .expect("claim")
            .expect("queued run");
            let session_id = Uuid::now_v7();
            report_location_health(
                store,
                location_id,
                &LocationHealthReport {
                    event_id: Uuid::now_v7(),
                    session_id,
                    target: input.target.clone(),
                    health: LocationHealth::Heartbeat {},
                },
            )
            .await
            .expect("register the location");
            let audit = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let work = LocationWorkRequest {
                request_id: Uuid::now_v7(),
                location_id,
                target: input.target.clone(),
                reason: "Check orders connectivity".into(),
                work: LocationWork::CheckConnection {},
            };
            request_location_work(store, (&audit, None), &work)
                .await
                .expect("queue work");
            let expires = Utc::now() + Duration::hours(1);
            let location = CredentialScope::Location { location_id };
            let location_token = issue_token(store, &audit, location, expires)
                .await
                .expect("location token");
            let (run_id, claim_id) = (claim.request.run_id, claim.claim_id);
            let worker = CredentialScope::Run { run_id, claim_id };
            let worker_token = issue_token(store, &audit, worker, expires)
                .await
                .expect("worker token");
            let api = start_api(store).await;
            let client = client_builder().build().expect("HTTP client");
            let named: reqwest::header::HeaderMap = test_case
                .sent
                .iter()
                .map(|release| {
                    (
                        reqwest::header::HeaderName::from_static("x-sqlbuild-version"),
                        reqwest::header::HeaderValue::from_static(release),
                    )
                })
                .collect();
            let poll = LocationWorkPoll {
                session_id,
                target: input.target.clone(),
                scope: LocationWorkScope::All,
                held: Vec::new(),
            };
            let polled = client
                .post(format!("{}/api/locations/{location_id}/work/poll", api.url))
                .bearer_auth(&location_token.bearer)
                .headers(named.clone())
                .json(&poll)
                .send()
                .await
                .expect("poll");
            let status = polled.status().as_u16();
            let body: Value = polled.json().await.unwrap_or(Value::Null);
            let worker_status = client
                .get(format!("{}/api/runs/{run_id}/execution", api.url))
                .bearer_auth(&worker_token.bearer)
                .headers(named.clone())
                .send()
                .await
                .expect("execution")
                .status()
                .as_u16();
            let claimed = rows(
                store,
                "SELECT claim_id FROM sqb_location_work WHERE request_id=$1",
                vec![Parameter::Id(work.request_id)],
            )
            .await;
            let refusal = |key: &str| body.get(key).and_then(Value::as_str).map(str::to_owned);
            let administrator = bootstrap_user(store, &audit, "orders-admin")
                .await
                .expect("administrator");
            let caps = ServerPoolCaps::default();
            let shown_refusal = || async {
                read_person_location_health(
                    store,
                    (&audit, administrator),
                    (location_id, &input.target),
                    (
                        DefaultRole::None,
                        &caps,
                        crate::runs::models::RunLogRetention::default(),
                    ),
                )
                .await
                .expect("location health")
                .release_refusal
                .map(|refused| refused.reason)
            };
            let shown = shown_refusal().await;
            report_location_health(
                store,
                location_id,
                &LocationHealthReport {
                    event_id: Uuid::now_v7(),
                    session_id,
                    target: input.target.clone(),
                    health: LocationHealth::Heartbeat {},
                },
            )
            .await
            .expect("check in on the server's release");
            let shown_after_check_in = shown_refusal().await;
            client
                .post(format!("{}/api/locations/{location_id}/work/poll", api.url))
                .bearer_auth(&location_token.bearer)
                .headers(named)
                .json(&poll)
                .send()
                .await
                .expect("poll again after another check-in");
            let audited = rows(
                store,
                "SELECT event_id FROM sqb_security_audit WHERE action='location.release_refused'",
                vec![],
            )
            .await
            .len();
            assert_eq!(
                (
                    (
                        status,
                        refusal("code"),
                        refusal("error"),
                        !claimed[0]["claim_id"].is_null()
                    ),
                    worker_status,
                    (shown, shown_after_check_in),
                    audited
                ),
                (
                    (
                        test_case.expected_poll.0,
                        test_case.expected_poll.1.map(str::to_owned),
                        test_case.expected_poll.2.map(str::to_owned),
                        test_case.expected_poll.3
                    ),
                    test_case.expected_worker_status,
                    (
                        test_case
                            .expected_refusal_shown
                            .then(|| test_case.expected_poll.2.map(str::to_owned))
                            .flatten(),
                        None
                    ),
                    usize::from(test_case.expected_refusal_shown)
                ),
                "{}",
                test_case.description
            );
            completed += 1;
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 5, "both backends run");
}
