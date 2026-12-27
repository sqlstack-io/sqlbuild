//! A polling sensor's function answers over the real outbound HTTP boundary, which returns data, never scheduler authority.

use crate::declarations::models::TriggerRecord;
use crate::sensors::models::SensorDefinition;
use dagnet_server::platform::models::LocationWorkScope;

use std::time::Duration;

use chrono::{TimeDelta, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::api::tests::helpers::{start_api, stop_api};
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::lease_helpers::expire_lease;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::work::connect_location_work::connect_location_work;
use crate::platform::models::{
    LocationHealth, LocationHealthReport, LocationWork, LocationWorkOutcome, LocationWorkResult,
};
use crate::runs::main::listings::list_runs::list_runs;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::sensors::tests::helpers::{evaluations, snapshot};
use crate::sensors::tests::test_types::{CustomSensorResultCase, SensorTestCase};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_server::runs::models::RunOrigin;
use dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation;
use dagnet_server::sensors::main::complete_sensor::complete_sensor;
use dagnet_server::sensors::models::{
    RequestedRun, SensorEvaluationOutcome, SensorFunctionOutcome,
};
use dagnet_store::store::errors::ControlError;

#[test]
fn given_custom_sensor_work_when_results_retry_then_cursor_runs_and_outcome_commit_atomically() {
    let test_cases = [
        SensorTestCase {
            description: "SQLite custom sensor protocol",
            backend: Backend::Sqlite,
            expected_runs: 2,
        },
        SensorTestCase {
            description: "PostgreSQL custom sensor protocol",
            backend: Backend::Postgres,
            expected_runs: 2,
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
            let sensor =
                &mut input.documents.get_mut("triggers").expect("triggers")["health_orders"];
            sensor.as_object_mut().expect("sensor").remove("when");
            sensor["function"] = json!("orders_ready");
            sensor["code_hash"] = json!("orders_v1");
            publish_snapshot(store, &input)
                .await
                .expect("publish custom sensor data");
            let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .remove(0);
            let context = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let token = issue_token(
                store,
                &context,
                CredentialScope::Location {
                    location_id: location,
                },
                Utc::now() + TimeDelta::hours(1),
            )
            .await
            .expect("scoped token");
            let api = start_api(store).await;
            let client =
                connect_location_work((&api.url, &token.bearer), location).expect("client");
            let poll = LocationWorkPoll {
                session_id: Uuid::now_v7(),
                target: "development".into(),
                scope: LocationWorkScope::All,
                held: Vec::new(),
            };
            report_location_health(
                store,
                location,
                &LocationHealthReport {
                    event_id: Uuid::now_v7(),
                    session_id: poll.session_id,
                    target: poll.target.clone(),
                    health: LocationHealth::Heartbeat {},
                },
            )
            .await
            .expect("register location instance");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let point = TransactionFault {
                description: "request and outbound work are atomic",
                table: "sqb_location_work",
                operation: "INSERT",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT, 'injected sensor request failure')",
                postgres_body: "RAISE EXCEPTION 'injected sensor request failure'",
            };
            install_fault(store, &point).await;
            assert!(
                begin_sensor_evaluation::<SensorDefinition>(
                    store,
                    &lease,
                    (trigger.trigger_id, None)
                )
                .await
                .is_err()
            );
            remove_fault(store, &point).await;
            assert!(
                evaluations(store).await.is_empty(),
                "request fact rolled back with work"
            );
            let requested = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("begin")
            .expect("due");
            assert_eq!(
                complete_sensor(store, &lease, &requested)
                    .await
                    .expect("still waiting"),
                0
            );
            assert_eq!(
                evaluations(store).await.len(),
                1,
                "no invented terminal phase while waiting"
            );
            let claim = client.poll(&poll).await.expect("poll").expect("work");
            assert_eq!(claim.request.request_id, requested.evaluation_id);
            assert_eq!(
                claim.request.work,
                LocationWork::EvaluateSensor {
                    evaluation: Box::new(requested.clone())
                }
            );
            assert_eq!(
                client.poll(&poll).await.expect("lost poll response"),
                Some(claim.clone())
            );
            let wrong = LocationWorkResult {
                claim_id: claim.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Connection { healthy: true },
            };
            assert!(
                client
                    .complete(requested.evaluation_id, &wrong)
                    .await
                    .is_err(),
                "wrong result kind"
            );
            let empty_key = LocationWorkResult {
                outcome: LocationWorkOutcome::SensorEvaluation {
                    outcome: SensorFunctionOutcome::Requested {
                        cursor: Some("unsafe".into()),
                        runs: vec![RequestedRun {
                            job: "orders".into(),
                            run_key: " ".into(),
                        }],
                    },
                },
                ..wrong.clone()
            };
            assert!(
                client
                    .complete(requested.evaluation_id, &empty_key)
                    .await
                    .is_err(),
                "empty keys fail closed"
            );
            let result = LocationWorkResult {
                outcome: LocationWorkOutcome::SensorEvaluation {
                    outcome: SensorFunctionOutcome::Requested {
                        cursor: Some("orders/page-2".into()),
                        runs: vec![
                            RequestedRun {
                                job: "orders".into(),
                                run_key: "orders-2".into(),
                            },
                            RequestedRun {
                                job: "orders".into(),
                                run_key: "orders-1".into(),
                            },
                            RequestedRun {
                                job: "orders".into(),
                                run_key: "orders-2".into(),
                            },
                        ],
                    },
                },
                ..wrong
            };
            assert!(
                client
                    .complete(requested.evaluation_id, &result)
                    .await
                    .expect("durable location result")
            );
            assert!(
                !client
                    .complete(requested.evaluation_id, &result)
                    .await
                    .expect("uncertain acknowledgement retry")
            );
            assert!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("runs")
                    .runs
                    .is_empty(),
                "location result alone has no queue authority"
            );
            for table in [
                "sqb_runs",
                "sqb_run_requests",
                "sqb_sensor_evaluation_events",
            ] {
                let point = TransactionFault {
                    description: "custom sensor atomic publication",
                    table,
                    operation: "INSERT",
                    condition: "",
                    sqlite_body: "SELECT RAISE(ABORT, 'injected sensor failure')",
                    postgres_body: "RAISE EXCEPTION 'injected sensor failure'",
                };
                install_fault(store, &point).await;
                assert!(complete_sensor(store, &lease, &requested).await.is_err());
                remove_fault(store, &point).await;
                assert!(
                    list_runs(store, (location, "development"), 100)
                        .await
                        .expect("rollback runs")
                        .runs
                        .is_empty()
                );
                assert_eq!(
                    evaluations(store).await.len(),
                    1,
                    "outcome rolled back with cursor and queue"
                );
                assert_eq!(
                    begin_sensor_evaluation::<SensorDefinition>(
                        store,
                        &lease,
                        (trigger.trigger_id, None)
                    )
                    .await
                    .expect("unchanged cursor"),
                    Some(requested.clone())
                );
            }
            let replica = second_store(store).await;
            assert_eq!(
                complete_sensor(&replica, &lease, &requested)
                    .await
                    .expect("replica commit"),
                test_case.expected_runs
            );
            assert_eq!(
                complete_sensor(store, &lease, &requested)
                    .await
                    .expect("retry commit"),
                0
            );
            let sensor_runs = list_runs(store, (location, "development"), 100)
                .await
                .expect("dedup runs")
                .runs;
            assert_eq!(
                sensor_runs.len(),
                test_case.expected_runs,
                "{}",
                test_case.description
            );
            for sensor_run in &sensor_runs {
                assert_eq!(
                    (
                        sensor_run.origin,
                        sensor_run.trigger_id,
                        sensor_run.trigger_name.as_deref(),
                        sensor_run.requested_by.as_str(),
                        sensor_run.requester_name.as_deref(),
                    ),
                    (
                        RunOrigin::Sensor,
                        Some(trigger.trigger_id),
                        Some(trigger.name.as_str()),
                        "system:sensor",
                        None,
                    ),
                    "{}",
                    test_case.description
                );
            }
            let facts = evaluations(store).await;
            let SensorEvaluationOutcome::Completed {
                cursor, run_ids, ..
            } = &facts.last().expect("completed").outcome
            else {
                panic!("completed phase required");
            };
            assert_eq!(cursor.custom.as_deref(), Some("orders/page-2"));
            assert_eq!(cursor.event_storage_id, requested.cursor.event_storage_id);
            assert_eq!(run_ids.len(), test_case.expected_runs);
            for result_case in [
                CustomSensorResultCase {
                    outcome: SensorFunctionOutcome::Requested {
                        cursor: Some("orders/page-2".into()),
                        runs: vec![
                            RequestedRun {
                                job: "orders".into(),
                                run_key: "orders-2".into(),
                            },
                            RequestedRun {
                                job: "orders".into(),
                                run_key: "orders-1".into(),
                            },
                        ],
                    },
                    expected_phase: "completed",
                    expected_cursor: Some("orders/page-2"),
                },
                CustomSensorResultCase {
                    outcome: SensorFunctionOutcome::Failed {
                        error:
                            "Traceback (most recent call last):\nValueError: orders \0feed is down"
                                .into(),
                    },
                    expected_phase: "failed",
                    expected_cursor: None,
                },
                CustomSensorResultCase {
                    outcome: SensorFunctionOutcome::TimedOut,
                    expected_phase: "timed_out",
                    expected_cursor: None,
                },
                CustomSensorResultCase {
                    outcome: SensorFunctionOutcome::Skipped {
                        cursor: Some("orders/page-3".into()),
                        reason: "No new orders".into(),
                    },
                    expected_phase: "completed",
                    expected_cursor: Some("orders/page-3"),
                },
            ] {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let pending = begin_sensor_evaluation::<SensorDefinition>(
                    store,
                    &lease,
                    (trigger.trigger_id, None),
                )
                .await
                .expect("next attempt")
                .expect("due");
                assert_eq!(
                    pending.cursor.custom.as_deref(),
                    Some("orders/page-2"),
                    "failed and timeout leave cursor unchanged"
                );
                let claim = client
                    .poll(&poll)
                    .await
                    .expect("next poll")
                    .expect("next work");
                assert_eq!(claim.request.request_id, pending.evaluation_id);
                let result = LocationWorkResult {
                    claim_id: claim.claim_id,
                    session_id: poll.session_id,
                    outcome: LocationWorkOutcome::SensorEvaluation {
                        outcome: result_case.outcome,
                    },
                };
                assert!(
                    client
                        .complete(pending.evaluation_id, &result)
                        .await
                        .expect("complete callback")
                );
                complete_sensor(store, &lease, &pending)
                    .await
                    .expect("apply phase");
                let facts = evaluations(store).await;
                let outcome = &facts.last().expect("terminal evaluation phase").outcome;
                assert_eq!(outcome.phase(), result_case.expected_phase);
                let payload = serde_json::to_value(outcome).expect("outcome payload");
                assert!(
                    !payload.to_string().contains("\\u0000"),
                    "{}: a traceback is stored without NUL",
                    test_case.description
                );
                assert_eq!(
                    payload["cursor"]["custom"].as_str(),
                    result_case.expected_cursor
                );
            }
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("still deduped")
                    .runs
                    .len(),
                test_case.expected_runs
            );
            tokio::time::sleep(Duration::from_secs(1)).await;
            let stale = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("request before takeover")
            .expect("due");
            let stale_claim = client
                .poll(&poll)
                .await
                .expect("claim before takeover")
                .expect("work");
            assert_eq!(stale_claim.request.request_id, stale.evaluation_id);
            expire_lease(store).await;
            assert!(
                client
                    .poll(&poll)
                    .await
                    .expect("no expired-epoch dispatch")
                    .is_none()
            );
            assert!(matches!(
                complete_sensor(store, &lease, &stale).await,
                Err(ControlError::Fenced(_))
            ));
            let successor = acquire_lease(&replica, (Uuid::now_v7(), None))
                .await
                .expect("takeover")
                .expect("leader");
            let late = LocationWorkResult {
                claim_id: stale_claim.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::SensorEvaluation {
                    outcome: SensorFunctionOutcome::Requested {
                        cursor: Some("uncommitted/stale".into()),
                        runs: vec![RequestedRun {
                            job: "orders".into(),
                            run_key: "must-not-queue".into(),
                        }],
                    },
                },
            };
            assert!(
                client
                    .complete(stale.evaluation_id, &late)
                    .await
                    .expect("late location result")
            );
            assert!(matches!(
                complete_sensor(&replica, &successor, &stale).await,
                Err(ControlError::Fenced(_))
            ));
            tokio::time::sleep(Duration::from_secs(1)).await;
            let recovered = begin_sensor_evaluation::<SensorDefinition>(
                &replica,
                &successor,
                (trigger.trigger_id, None),
            )
            .await
            .expect("recover abandoned callback")
            .expect("due after minimum interval");
            assert_eq!(recovered.cursor.custom.as_deref(), Some("orders/page-3"));
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("no stale queued request")
                    .runs
                    .len(),
                test_case.expected_runs
            );
            assert_eq!(
                evaluations(store)
                    .await
                    .iter()
                    .filter(|fact| fact.request.evaluation_id == stale.evaluation_id
                        && matches!(fact.outcome, SensorEvaluationOutcome::Abandoned { .. }))
                    .count(),
                1
            );
            assert_eq!(
                client
                    .poll(&poll)
                    .await
                    .expect("new epoch work")
                    .expect("new claim")
                    .request
                    .request_id,
                recovered.evaluation_id,
                "retired evaluation must not block or execute before current work"
            );
            close_store(replica).await;
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
