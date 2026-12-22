use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::work::connect_location_work::connect_location_work;
use crate::platform::main::work::location_work::location_work;
use crate::platform::main::work::request_location_work::request_location_work;
use dagnet_server::platform::models::LocationWorkScope;

use crate::platform::models::{
    LocationHealth, LocationHealthReport, LocationWork, LocationWorkOutcome, LocationWorkRecord,
    LocationWorkRequest, LocationWorkResult,
};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use chrono::{Duration, Utc};
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::models::ApiErrorCode;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::platform::models::{LocationWorkPoll, LocationWorkProgress};
use reqwest::StatusCode;
use uuid::Uuid;

use crate::api::tests::helpers::{age_refusals, check_in, refusals, refused, start_api, stop_api};
use crate::api::tests::test_types::{LocationWorkTestCase, WorkRefusalTestCase};
use crate::api::tests::work_helpers::execute;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::snapshot;
use dagnet_api::tls::main::client_builder::client_builder;

#[test]
fn given_outbound_work_when_claimed_retried_or_replaced_then_scope_and_immutable_results_are_enforced()
 {
    let test_cases = [
        LocationWorkTestCase {
            description: "SQLite outbound work",
            backend: Backend::Sqlite,
            expected_generation: 1,
        },
        LocationWorkTestCase {
            description: "PostgreSQL outbound work",
            backend: Backend::Postgres,
            expected_generation: 1,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("fresh migration");
            migrate_store(store).await.expect("repeat migration");
            let location_id = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let other = create_location(store, "inventory", "test-admin")
                .await
                .expect("other location");
            let audit = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let request = LocationWorkRequest {
                request_id: Uuid::now_v7(),
                location_id,
                target: "preview #1".into(),
                reason: "Check orders connectivity".into(),
                work: LocationWork::CheckConnection {},
            };
            assert!(
                request_location_work(store, (&audit, None), &request)
                    .await
                    .is_err(),
                "unpublished target"
            );
            let mut input = snapshot(location_id);
            input.target.clone_from(&request.target);
            publish_snapshot(store, &input).await.expect("publish");
            check_in(store, location_id, &request.target).await;
            let invalid_audit = AuditContext {
                granting_role: String::new(),
                ..audit.clone()
            };
            assert!(
                request_location_work(store, (&invalid_audit, None), &request)
                    .await
                    .is_err()
            );
            assert!(
                location_work(store, request.request_id)
                    .await
                    .expect("rolled back read")
                    .is_none()
            );
            assert!(
                request_location_work(store, (&audit, None), &request)
                    .await
                    .expect("enqueue")
            );
            let original = location_work(store, request.request_id)
                .await
                .expect("read")
                .expect("request");
            input.generation = 2;
            publish_snapshot(store, &input).await.expect("republish");
            assert!(
                !request_location_work(store, (&audit, None), &request)
                    .await
                    .expect("retry after redeploy")
            );
            assert_eq!(
                location_work(store, request.request_id)
                    .await
                    .expect("read"),
                Some(original.clone())
            );
            let changed = LocationWorkRequest {
                reason: "Different request".into(),
                ..request.clone()
            };
            assert!(
                request_location_work(store, (&audit, None), &changed)
                    .await
                    .is_err()
            );
            let changed_actor = AuditContext {
                actor: "another-admin".into(),
                ..audit.clone()
            };
            assert!(
                request_location_work(store, (&changed_actor, None), &request)
                    .await
                    .is_err()
            );
            let token = issue_token(
                store,
                &audit,
                CredentialScope::Location { location_id },
                Utc::now() + Duration::hours(1),
            )
            .await
            .expect("token");
            let api = start_api(store).await;
            let worker =
                connect_location_work((&api.url, &token.bearer), location_id).expect("work client");
            let poll = LocationWorkPoll {
                session_id: Uuid::now_v7(),
                target: request.target.clone(),
                scope: LocationWorkScope::All,
                held: Vec::new(),
            };
            assert!(
                matches!(
                    worker.poll(&poll).await,
                    Err(ClientError::Refused {
                        status: StatusCode::BAD_REQUEST,
                        code: Some(ApiErrorCode::UnregisteredInstance),
                        reason,
                        ..
                    }) if reason == "this location process hasn't checked in for this target yet; it can ask again after its next check-in"
                ),
                "a poll before registering is refused with the server's reason and code"
            );
            for session_id in [poll.session_id, Uuid::nil()] {
                report_location_health(
                    store,
                    location_id,
                    &LocationHealthReport {
                        event_id: Uuid::now_v7(),
                        session_id,
                        target: poll.target.clone(),
                        health: LocationHealth::Heartbeat {},
                    },
                )
                .await
                .expect("register instance");
            }
            let wrong_target = LocationWorkPoll {
                target: "another target".into(),
                ..poll.clone()
            };
            assert!(worker.poll(&wrong_target).await.is_err());
            let foreign =
                connect_location_work((&api.url, &token.bearer), other).expect("foreign client");
            assert!(matches!(
                foreign.poll(&poll).await,
                Err(ClientError::Rejected(StatusCode::FORBIDDEN))
            ));
            let client = client_builder().build().expect("HTTP client");
            let url = format!("{}/api/locations/{location_id}/work", api.url);
            let response = client
                .post(format!("{url}/poll"))
                .header("Content-Type", "application/json")
                .body("invalid")
                .send()
                .await
                .expect("anonymous");
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            let claim = worker.poll(&poll).await.expect("poll").expect("claim");
            assert_eq!(
                claim.generation, test_case.expected_generation,
                "{}: request remains pinned despite redeployment",
                test_case.description
            );
            assert_eq!(claim.request, request);
            let progress = LocationWorkProgress {
                claim_id: claim.claim_id,
                session_id: poll.session_id,
                step: "Checking connection".into(),
            };
            assert!(matches!(
                foreign.progress(request.request_id, &progress).await,
                Err(ClientError::Rejected(StatusCode::FORBIDDEN))
            ));
            assert!(matches!(
                worker.progress(request.request_id, &progress).await,
                Err(ClientError::Refused { status: StatusCode::BAD_REQUEST, reason, .. })
                    if reason == "only plans and republishes report progress"
            ));
            assert_eq!(
                worker.poll(&poll).await.expect("lost poll response retry"),
                Some(claim.clone())
            );
            let replacement = LocationWorkPoll {
                session_id: Uuid::nil(),
                ..poll.clone()
            };
            assert!(
                worker
                    .poll(&replacement)
                    .await
                    .expect("another instance")
                    .is_none()
            );
            let stale = LocationWorkResult {
                claim_id: claim.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Connection { healthy: false },
            };
            execute(
                store,
                "UPDATE sqb_location_work SET claimed_until='2000-01-01T00:00:00Z'",
            )
            .await;
            assert!(matches!(
                worker.complete(request.request_id, &stale).await,
                Err(ClientError::Refused {
                    status: StatusCode::CONFLICT,
                    ..
                })
            ));
            let reclaimed = worker
                .poll(&replacement)
                .await
                .expect("reclaim")
                .expect("new claim");
            assert_ne!(claim.claim_id, reclaimed.claim_id);
            assert!(matches!(
                worker.complete(request.request_id, &stale).await,
                Err(ClientError::Refused {
                    status: StatusCode::CONFLICT,
                    ..
                })
            ));
            let result = LocationWorkResult {
                claim_id: reclaimed.claim_id,
                session_id: replacement.session_id,
                outcome: LocationWorkOutcome::Superseded {},
            };
            assert!(
                worker
                    .complete(request.request_id, &result)
                    .await
                    .expect("complete")
            );
            execute(store, "UPDATE sqb_location_work SET expires_at='2000-01-01T00:00:00Z', claimed_until='2000-01-01T00:00:00Z'").await;
            assert!(
                !worker
                    .complete(request.request_id, &result)
                    .await
                    .expect("lost acknowledgement retry after expiry")
            );
            let changed_result = LocationWorkResult {
                outcome: LocationWorkOutcome::Connection { healthy: true },
                ..result.clone()
            };
            assert!(
                worker
                    .complete(request.request_id, &changed_result)
                    .await
                    .is_err()
            );
            assert!(
                worker
                    .poll(&poll)
                    .await
                    .expect("completed excluded")
                    .is_none()
            );
            let response = client
                .get(format!("{url}/{}", request.request_id))
                .bearer_auth(&token.bearer)
                .header(
                    crate::releases::constants::VERSION_HEADER,
                    crate::releases::constants::TEST_RELEASE,
                )
                .send()
                .await
                .expect("result read");
            assert_eq!(response.headers()["cache-control"], "no-store");
            let record: LocationWorkRecord = response.json().await.expect("typed result");
            assert_eq!(record.result_json, Some(result));
            assert!(record.completed_at.is_some());
            let next = LocationWorkRequest {
                request_id: Uuid::now_v7(),
                ..request
            };
            request_location_work(store, (&audit, None), &next)
                .await
                .expect("another request");
            execute(
                store,
                "UPDATE sqb_location_work SET expires_at='2000-01-01T00:00:00Z'",
            )
            .await;
            assert!(
                worker
                    .poll(&poll)
                    .await
                    .expect("expired excluded")
                    .is_none()
            );
            let sync = LocationWorkRequest {
                request_id: Uuid::now_v7(),
                work: LocationWork::SyncWarehouse {},
                ..next
            };
            request_location_work(store, (&audit, None), &sync)
                .await
                .expect("sync request");
            let claim = worker.poll(&poll).await.expect("poll").expect("sync claim");
            assert_eq!(claim.request.work, LocationWork::SyncWarehouse {});
            let answer = |outcome| LocationWorkResult {
                claim_id: claim.claim_id,
                session_id: poll.session_id,
                outcome,
            };
            assert!(
                worker
                    .complete(
                        sync.request_id,
                        &answer(LocationWorkOutcome::Connection { healthy: true })
                    )
                    .await
                    .is_err(),
                "a sync request is not answered by a connection result"
            );
            assert!(
                worker
                    .complete(
                        sync.request_id,
                        &answer(LocationWorkOutcome::SyncStarted {})
                    )
                    .await
                    .expect("sync started")
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_process_the_server_doesnt_know_when_its_work_requests_are_refused_then_the_target_is_a_problem_only_while_refusals_last_past_the_grace()
 {
    let test_cases = [
        WorkRefusalTestCase {
            description: "SQLite work refusals",
            backend: Backend::Sqlite,
            expected_within_grace: (1, false),
            expected_past_grace: (2, true),
            expected_after_check_in: (Some(true), 2, false),
        },
        WorkRefusalTestCase {
            description: "PostgreSQL work refusals",
            backend: Backend::Postgres,
            expected_within_grace: (1, false),
            expected_past_grace: (2, true),
            expected_after_check_in: (Some(true), 2, false),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migration");
            let location_id = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location_id))
                .await
                .expect("published target");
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
                Utc::now() + Duration::hours(1),
            )
            .await
            .expect("token");
            let api = start_api(store).await;
            let worker =
                connect_location_work((&api.url, &token.bearer), location_id).expect("work client");
            let poll = LocationWorkPoll {
                session_id: Uuid::now_v7(),
                target: "development".into(),
                scope: LocationWorkScope::All,
                held: Vec::new(),
            };
            let made_up = LocationWorkPoll {
                target: "a target it never published".into(),
                ..poll.clone()
            };
            for request in [&made_up, &made_up, &poll, &poll, &poll] {
                assert!(
                    worker.poll(request).await.is_err(),
                    "{}: an unknown process is refused",
                    test_case.description
                );
            }
            assert_eq!(
                (refusals(store).await, refused(store, location_id).await),
                test_case.expected_within_grace,
                "{}: a target never published records nothing, retries within the repeat window are recorded once, and a new refusal is no problem yet",
                test_case.description
            );
            age_refusals(store).await;
            assert!(
                !refused(store, location_id).await,
                "{}: refusals that stopped are no problem; the location stopped asking",
                test_case.description
            );
            assert!(worker.poll(&poll).await.is_err());
            assert_eq!(
                (refusals(store).await, refused(store, location_id).await),
                test_case.expected_past_grace,
                "{}: refusals that started over a minute ago and still go on are a problem",
                test_case.description
            );
            report_location_health(
                store,
                location_id,
                &LocationHealthReport {
                    event_id: Uuid::now_v7(),
                    session_id: poll.session_id,
                    target: poll.target.clone(),
                    health: LocationHealth::Heartbeat {},
                },
            )
            .await
            .expect("check-in");
            assert_eq!(
                (
                    worker.poll(&poll).await.ok().map(|claim| claim.is_none()),
                    refusals(store).await,
                    refused(store, location_id).await
                ),
                test_case.expected_after_check_in,
                "{}: the check-in clears the problem and the process is no longer refused",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
