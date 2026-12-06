use std::collections::BTreeMap;

use crate::api::errors::ClientError;
use crate::credentials::main::tokens::issue_token::issue_token;
use crate::credentials::models::{AuditContext, CredentialScope};
use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{
    NodeOutcome, RunAuthority, RunChange, RunChangeRequest, RunOutcome, RunStatus,
};
use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::errors::ControlError;
use crate::store::main::migrate_store::migrate_store;
use crate::worker::errors::WorkerError;
use crate::worker::main::connect_worker::connect_worker;
use crate::worker::main::open_outbox::open_outbox;
use crate::worker::main::start_worker::start_worker;
use axum::Router;
use axum::response::Redirect;
use axum::routing::get;
use chrono::Utc;
use uuid::Uuid;

use crate::api::tests::helpers::{start_api, stop_api};
use crate::api::tests::output_helpers::{chunk, output_contract};
use crate::api::tests::recall_helpers::recall_contract;
use crate::api::tests::test_types::{
    ApiContractTestCase, DriftedWorkerTestCase, OlderNodeReport, OlderServerReportTestCase,
    PreviousRunReport, PreviousServerTestCase, TestApi, WorkerDeadlineTestCase,
    WorkerRedirectTestCase,
};
use crate::credentials::tests::location_helpers::create_location;
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_claimed_run_when_a_worker_connects_then_it_verifies_before_start_and_reports_are_retryable()
 {
    let test_cases = [
        ApiContractTestCase {
            description: "SQLite worker HTTP lifecycle",
            backend: Backend::Sqlite,
            expected_status: RunStatus::Success,
        },
        ApiContractTestCase {
            description: "PostgreSQL worker HTTP lifecycle",
            backend: Backend::Postgres,
            expected_status: RunStatus::Success,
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
            let baseline = snapshot(location);
            let publication = publish_snapshot(store, &baseline).await.expect("publish");
            queue(
                store,
                &request((location, publication.snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("acquire")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let claim = claim_next_run(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("work");
            let identity = (claim.request.run_id, claim.claim_id);
            let token = issue_token(
                store,
                &AuditContext {
                    actor: "test-admin".into(),
                    granting_role: "admin".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                },
                CredentialScope::Run {
                    run_id: identity.0,
                    claim_id: identity.1,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("worker token");
            let api = start_api(store).await;
            let worker = connect_worker(&api.url, &token.bearer, identity).expect("worker client");
            assert!(
                !format!("{worker:?}").contains(&token.bearer),
                "{}",
                test_case.description
            );
            let wrong_claim = connect_worker(&api.url, &token.bearer, (identity.0, Uuid::now_v7()))
                .expect("different local claim");
            assert!(
                matches!(
                    wrong_claim.execution().await,
                    Err(WorkerError::Configuration(_))
                ),
                "{}",
                test_case.description
            );
            change_run(
                store,
                RunAuthority::Scheduler(&lease),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: identity.0,
                    claim_id: Some(identity.1),
                    change: RunChange::Launched { container_id: None },
                },
            )
            .await
            .expect("record process launch");
            let session = start_worker(&worker, &baseline)
                .await
                .expect("verified start");
            output_contract(store, &worker, identity.1).await;
            let recall_batch = recall_contract(store, &worker, identity.1).await;
            assert_eq!(session.execution.claim, claim, "{}", test_case.description);
            assert_eq!(
                start_worker(&worker, &baseline)
                    .await
                    .expect("retry start")
                    .execution,
                session.execution,
                "{}",
                test_case.description
            );
            assert!(
                !worker
                    .heartbeat()
                    .await
                    .expect("heartbeat")
                    .cancel_requested,
                "{}",
                test_case.description
            );
            let started = Uuid::now_v7();
            assert!(
                worker
                    .report(
                        started,
                        RunChange::NodeStarted {
                            node_key: "orders".into()
                        }
                    )
                    .await
                    .expect("node start"),
                "{}",
                test_case.description
            );
            assert!(
                !worker
                    .report(
                        started,
                        RunChange::NodeStarted {
                            node_key: "orders".into()
                        }
                    )
                    .await
                    .expect("retry node start"),
                "{}",
                test_case.description
            );
            let finished = RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: identity.0,
                claim_id: Some(identity.1),
                change: RunChange::NodeFinished {
                    node_key: "orders".into(),
                    outcome: NodeOutcome::Success,
                    rows_affected: Some(7),
                    table_rows: None,
                    no_change_reason: None,
                    error_code: None,
                    skipped_because_of: None,
                    error_message: None,
                    phase: None,
                    action: None,
                    warnings: Vec::new(),
                },
            };
            let foreign = RunChangeRequest {
                claim_id: Some(Uuid::now_v7()),
                ..finished.clone()
            };
            assert!(
                matches!(
                    worker.report_batch(&[finished.clone(), foreign]).await,
                    Err(ClientError::Rejected(reqwest::StatusCode::FORBIDDEN))
                ),
                "{}: a batch carrying another claim's change is refused whole",
                test_case.description
            );
            assert!(
                matches!(
                    worker.report_batch(&vec![finished.clone(); 501]).await,
                    Err(ClientError::Rejected(reqwest::StatusCode::BAD_REQUEST))
                ),
                "{}: a batch past 500 changes is refused",
                test_case.description
            );
            assert!(
                matches!(
                    worker
                        .report(
                            Uuid::now_v7(),
                            RunChange::WorkerLost {
                                worker_id: identity.1,
                                last_heartbeat_at: None,
                                exit_code: None,
                            }
                        )
                        .await,
                    Err(WorkerError::Rejected(reqwest::StatusCode::BAD_REQUEST))
                ),
                "{}: only the server says a run's worker was lost",
                test_case.description
            );
            // A batch whose acknowledgement was lost is sent again with the same event IDs.
            for expected in [true, false] {
                assert_eq!(
                    worker
                        .report_batch(std::slice::from_ref(&finished))
                        .await
                        .expect("node outcome batch")
                        .applied,
                    vec![expected],
                    "{}",
                    test_case.description
                );
            }
            let outboxed = worker.clone();
            let late = tokio::task::spawn_blocking(move || {
                let open = || {
                    open_outbox(
                        &outboxed,
                        (
                            std::time::Duration::from_secs(5),
                            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                        ),
                    )
                };
                let outbox = open()?;
                outbox.push(RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: identity.0,
                    claim_id: Some(identity.1),
                    change: RunChange::Finished {
                        outcome: RunOutcome::Success,
                        reason: "warehouse work completed".into(),
                        exit_code: Some(0),
                    },
                })?;
                outbox.drain()?;
                // A change buffered past the run's end, as after a reconnect, is refused, never merged in.
                let reconnected = open()?;
                reconnected.push(RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: identity.0,
                    claim_id: Some(identity.1),
                    change: RunChange::NodeStarted {
                        node_key: "orders".into(),
                    },
                })?;
                Ok::<_, WorkerError>(reconnected.drain())
            })
            .await
            .expect("outbox thread")
            .expect("finish through the outbox");
            assert!(
                matches!(&late, Err(WorkerError::Unreported(reason))
                    if reason.contains("has already ended this run or given it to another worker")),
                "{}: {late:?}",
                test_case.description
            );
            assert!(matches!(
                worker.publish_recall(&recall_batch).await,
                Err(WorkerError::Rejected(reqwest::StatusCode::UNAUTHORIZED))
            ));
            assert!(matches!(
                worker
                    .publish_output(&[chunk(
                        5,
                        sqlbuild_recall::records::models::OutputStream::Stdout,
                        b"late"
                    )])
                    .await,
                Err(WorkerError::Rejected(reqwest::StatusCode::UNAUTHORIZED))
            ));
            let runs = list_runs(store, (location, "development"), 10)
                .await
                .expect("completed");
            assert_eq!(
                runs[0].status, test_case.expected_status,
                "{}",
                test_case.description
            );
            assert!(
                matches!(
                    worker.heartbeat().await,
                    Err(WorkerError::Rejected(reqwest::StatusCode::UNAUTHORIZED))
                ),
                "{}",
                test_case.description
            );
            queue(
                store,
                &request((location, publication.snapshot_id), 2, 0, &["orders"]),
            )
            .await;
            let cancelled_claim = claim_next_run(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim another run")
                .expect("queued work");
            let cancelled_identity = (cancelled_claim.request.run_id, cancelled_claim.claim_id);
            let cancelled_token = issue_token(
                store,
                &AuditContext {
                    actor: "test-admin".into(),
                    granting_role: "admin".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                },
                CredentialScope::Run {
                    run_id: cancelled_identity.0,
                    claim_id: cancelled_identity.1,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("another worker credential");
            change_run(
                store,
                RunAuthority::Scheduler(&lease),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: cancelled_identity.0,
                    claim_id: Some(cancelled_identity.1),
                    change: RunChange::Launched { container_id: None },
                },
            )
            .await
            .expect("another launched process");
            change_run(
                store,
                RunAuthority::Operator(&AuditContext {
                    actor: "test-operator".into(),
                    granting_role: "operator".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                }),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: cancelled_identity.0,
                    claim_id: Some(cancelled_identity.1),
                    change: RunChange::CancelRequested {
                        actor: "test-operator".into(),
                        reason: "Stop before execution".into(),
                    },
                },
            )
            .await
            .expect("cancel before execution");
            let cancelled_worker =
                connect_worker(&api.url, &cancelled_token.bearer, cancelled_identity)
                    .expect("cancelled worker connection");
            assert!(
                matches!(
                    start_worker(&cancelled_worker, &baseline).await,
                    Err(WorkerError::Cancelled)
                ),
                "{}",
                test_case.description
            );
            let runs = list_runs(store, (location, "development"), 10)
                .await
                .expect("cancelled run has not started");
            let cancelled_run = runs
                .iter()
                .find(|run| run.run_id == cancelled_identity.0)
                .expect("cancelled projection");
            assert_eq!(
                cancelled_run.status,
                RunStatus::Launched,
                "{}",
                test_case.description
            );
            assert!(
                cancelled_run.started_at.is_none(),
                "{}",
                test_case.description
            );
            holder.abort();
            drop(session);
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_credentialed_worker_when_the_server_redirects_then_the_redirect_is_not_followed() {
    let test_cases = [WorkerRedirectTestCase {
        description: "a run bearer must not be forwarded by an API redirect",
        expected_status: reqwest::StatusCode::TEMPORARY_REDIRECT,
    }];
    for test_case in test_cases {
        run(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("isolated redirect server");
            let url = format!("http://{}", listener.local_addr().expect("address"));
            let application = Router::new().route(
                "/api/runs/{run_id}/execution",
                get(|| async { Redirect::temporary("/must-not-receive-a-credential") }),
            );
            let (shutdown, signal) = tokio::sync::oneshot::channel();
            let task = tokio::spawn(async move {
                axum::serve(listener, application)
                    .with_graceful_shutdown(async {
                        let _ = signal.await;
                    })
                    .await
                    .map_err(ControlError::from)
            });
            let api = TestApi {
                url,
                shutdown,
                task,
            };
            let client = connect_worker(
                &api.url,
                "synthetic-worker-bearer",
                (Uuid::now_v7(), Uuid::now_v7()),
            )
            .expect("worker client");
            let Err(WorkerError::Rejected(status)) = client.execution().await else {
                panic!("{}", test_case.description);
            };
            assert_eq!(
                status, test_case.expected_status,
                "{}",
                test_case.description
            );
            stop_api(api).await;
        });
    }
}

#[test]
fn given_an_older_server_when_a_worker_reports_error_text_then_the_refusal_asks_for_a_server_upgrade()
 {
    let test_cases = [
        OlderServerReportTestCase {
            description: "a report without error text keeps working",
            error_message: None,
            expected_upgrade_refusal: false,
        },
        OlderServerReportTestCase {
            description: "error text the older server cannot read names the upgrade order",
            error_message: Some("Conversion Error: could not convert 'n/a' to INT32"),
            expected_upgrade_refusal: true,
        },
    ];
    run(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("isolated older server");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let application = Router::new().route(
            "/api/runs/{run_id}/events",
            axum::routing::post(|axum::Json(_): axum::Json<OlderNodeReport>| async {
                axum::Json(serde_json::json!({"applied": true}))
            }),
        );
        let (shutdown, signal) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            axum::serve(listener, application)
                .with_graceful_shutdown(async {
                    let _ = signal.await;
                })
                .await
                .map_err(ControlError::from)
        });
        let api = TestApi {
            url,
            shutdown,
            task,
        };
        let client = connect_worker(
            &api.url,
            "synthetic-worker-bearer",
            (Uuid::now_v7(), Uuid::now_v7()),
        )
        .expect("worker client");
        for test_case in test_cases {
            let reported = client
                .report(
                    Uuid::now_v7(),
                    RunChange::NodeFinished {
                        node_key: "model:orders".into(),
                        outcome: NodeOutcome::Failed,
                        rows_affected: None,
                        table_rows: None,
                        no_change_reason: None,
                        error_code: Some("R002".into()),
                        skipped_because_of: None,
                        error_message: test_case.error_message.map(str::to_owned),
                        phase: None,
                        action: None,
                        warnings: Vec::new(),
                    },
                )
                .await;
            let message = reported.as_ref().err().map(ToString::to_string);
            assert_eq!(
                (
                    reported.is_ok(),
                    matches!(reported, Err(WorkerError::OlderServer)),
                    message
                        .is_some_and(|text| text.contains("upgrade the server before its workers")),
                ),
                (
                    !test_case.expected_upgrade_refusal,
                    test_case.expected_upgrade_refusal,
                    test_case.expected_upgrade_refusal
                ),
                "{}",
                test_case.description
            );
        }
        stop_api(api).await;
    });
}

#[test]
fn given_a_slow_recall_server_when_the_delivery_deadline_expires_then_the_native_store_stops_waiting()
 {
    use sqlbuild_recall::records::models::RowEnvelope;
    use sqlbuild_recall::store::errors::StoreErrorKind;
    use sqlbuild_recall::writer::models::SessionStore;
    use std::time::{Duration, Instant};

    let test_cases = [
        WorkerDeadlineTestCase {
            description: "HTTP wait expires within the close budget",
            budget: Duration::from_millis(50),
            expected_kind: StoreErrorKind::Busy,
            expected_arrival: true,
        },
        WorkerDeadlineTestCase {
            description: "expired budget sends no request",
            budget: Duration::ZERO,
            expected_kind: StoreErrorKind::Busy,
            expected_arrival: false,
        },
    ];
    for test_case in test_cases {
        run(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind slow server");
            let url = format!(
                "http://{}",
                listener.local_addr().expect("slow server address")
            );
            let arrived = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let observed = arrived.clone();
            let application = Router::new().route(
                "/api/runs/{run_id}/recall",
                axum::routing::post(move || {
                    let arrived = arrived.clone();
                    async move {
                        arrived.store(true, std::sync::atomic::Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        axum::Json(sqlbuild_recall::store::models::InsertOutcome::default())
                    }
                }),
            );
            let task = tokio::spawn(async move { axum::serve(listener, application).await });
            let client = connect_worker(
                &url,
                "synthetic-worker-bearer",
                (Uuid::now_v7(), Uuid::now_v7()),
            )
            .expect("connect worker to slow server");
            let SessionStore::Hosted(opener) = client.recall_store() else {
                panic!("hosted store")
            };
            tokio::task::spawn_blocking(move || {
                let envelope = RowEnvelope {
                    invocation_id: "deadline".into(),
                    invocation_started_at: "2026-01-02T03:04:05Z".into(),
                    producer_version: "test".into(),
                };
                let store = opener
                    .open(&envelope, Instant::now() + Duration::from_secs(1))
                    .expect("open HTTP store");
                let started = Instant::now();
                let error = store
                    .insert(&[], started + test_case.budget)
                    .expect_err("deadline rejects delivery");
                assert_eq!(
                    error.kind, test_case.expected_kind,
                    "{}",
                    test_case.description
                );
                assert!(
                    started.elapsed() < Duration::from_secs(1),
                    "{}",
                    test_case.description
                );
            })
            .await
            .expect("join slow-server publication");
            assert_eq!(
                observed.load(std::sync::atomic::Ordering::SeqCst),
                test_case.expected_arrival,
                "{}",
                test_case.description
            );
            task.abort();
            let _ = task.await;
        });
    }
}

#[test]
fn given_a_server_older_than_node_results_when_a_worker_reports_them_then_the_refusal_asks_for_a_server_upgrade()
 {
    let finished = |outcome, table_rows| RunChange::NodeFinished {
        node_key: "model:orders".into(),
        outcome,
        rows_affected: None,
        table_rows,
        no_change_reason: None,
        error_code: None,
        skipped_because_of: None,
        error_message: None,
        phase: None,
        action: None,
        warnings: Vec::new(),
    };
    let test_cases = [
        PreviousServerTestCase {
            description: "a report without the new facts keeps working",
            change: finished(NodeOutcome::Success, None),
            expected_upgrade_refusal: false,
        },
        PreviousServerTestCase {
            description: "a rebuilt table's row count names the upgrade order",
            change: finished(NodeOutcome::Success, Some(500)),
            expected_upgrade_refusal: true,
        },
        PreviousServerTestCase {
            description: "a node the run never reached names the upgrade order",
            change: finished(NodeOutcome::NotRun, None),
            expected_upgrade_refusal: true,
        },
        PreviousServerTestCase {
            description: "rows written so far name the upgrade order",
            change: RunChange::NodeProgress {
                node_key: "model:orders".into(),
                rows_so_far: 120,
            },
            expected_upgrade_refusal: true,
        },
    ];
    run(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("isolated older server");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let application = Router::new().route(
            "/api/runs/{run_id}/events",
            axum::routing::post(|axum::Json(_): axum::Json<PreviousRunReport>| async {
                axum::Json(serde_json::json!({"applied": true}))
            }),
        );
        let (shutdown, signal) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            axum::serve(listener, application)
                .with_graceful_shutdown(async {
                    let _ = signal.await;
                })
                .await
                .map_err(ControlError::from)
        });
        let api = TestApi {
            url,
            shutdown,
            task,
        };
        let client = connect_worker(
            &api.url,
            "synthetic-worker-bearer",
            (Uuid::now_v7(), Uuid::now_v7()),
        )
        .expect("worker client");
        for test_case in test_cases {
            let reported = client.report(Uuid::now_v7(), test_case.change).await;
            let message = reported.as_ref().err().map(ToString::to_string);
            assert_eq!(
                (
                    reported.is_ok(),
                    matches!(reported, Err(WorkerError::OlderServer)),
                    message
                        .is_some_and(|text| text.contains("upgrade the server before its workers")),
                ),
                (
                    !test_case.expected_upgrade_refusal,
                    test_case.expected_upgrade_refusal,
                    test_case.expected_upgrade_refusal
                ),
                "{}",
                test_case.description
            );
        }
        stop_api(api).await;
    });
}

#[test]
fn given_a_worker_whose_project_differs_from_the_pinned_snapshot_when_it_starts_then_the_run_fails_naming_the_difference()
 {
    let test_cases = [
        DriftedWorkerTestCase {
            description: "SQLite: a model added after the snapshot was published",
            backend: Backend::Sqlite,
            drift: |input| {
                let orders = input.nodes["orders"].clone();
                input.nodes.insert("returns".into(), orders);
            },
            requested: Vec::new(),
            expected_status: RunStatus::Failed,
            expected_reason: Some(
                "Couldn't run: the worker's project differs from the snapshot this run pinned (worker node set differs from the pinned snapshot: returns is not in it); nothing ran",
            ),
        },
        DriftedWorkerTestCase {
            description: "PostgreSQL: a model added after the snapshot was published",
            backend: Backend::Postgres,
            drift: |input| {
                let orders = input.nodes["orders"].clone();
                input.nodes.insert("returns".into(), orders);
            },
            requested: Vec::new(),
            expected_status: RunStatus::Failed,
            expected_reason: Some(
                "Couldn't run: the worker's project differs from the snapshot this run pinned (worker node set differs from the pinned snapshot: returns is not in it); nothing ran",
            ),
        },
        DriftedWorkerTestCase {
            description: "SQLite: an unselected dependency edited",
            backend: Backend::Sqlite,
            drift: |input| {
                input.nodes.get_mut("inventory").expect("inventory").raw_sql =
                    Some("select 2 as id".into());
            },
            requested: Vec::new(),
            expected_status: RunStatus::Failed,
            expected_reason: Some(
                "Couldn't run: the worker's project differs from the snapshot this run pinned (worker node content differs from the pinned snapshot: inventory); nothing ran",
            ),
        },
        DriftedWorkerTestCase {
            description: "SQLite: a run cancelled before its drifted worker starts is left for the supervisor to record as cancelled",
            backend: Backend::Sqlite,
            drift: |input| {
                let orders = input.nodes["orders"].clone();
                input.nodes.insert("returns".into(), orders);
            },
            requested: vec![RunChange::CancelRequested {
                actor: "test-admin".into(),
                reason: "stale".into(),
            }],
            expected_status: RunStatus::Launched,
            expected_reason: None,
        },
        DriftedWorkerTestCase {
            description: "PostgreSQL: a model removed",
            backend: Backend::Postgres,
            drift: |input| {
                input.nodes.remove("products");
            },
            requested: Vec::new(),
            expected_status: RunStatus::Failed,
            expected_reason: Some(
                "Couldn't run: the worker's project differs from the snapshot this run pinned (worker node set differs from the pinned snapshot: products is missing); nothing ran",
            ),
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
            let baseline = snapshot(location);
            let publication = publish_snapshot(store, &baseline).await.expect("publish");
            queue(
                store,
                &request((location, publication.snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("acquire")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let claim = claim_next_run(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("work");
            let identity = (claim.request.run_id, claim.claim_id);
            change_run(
                store,
                RunAuthority::Scheduler(&lease),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: identity.0,
                    claim_id: Some(identity.1),
                    change: RunChange::Launched { container_id: None },
                },
            )
            .await
            .expect("record process launch");
            let token = issue_token(
                store,
                &AuditContext {
                    actor: "test-admin".into(),
                    granting_role: "admin".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                },
                CredentialScope::Run {
                    run_id: identity.0,
                    claim_id: identity.1,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("worker token");
            let api = start_api(store).await;
            let worker = connect_worker(&api.url, &token.bearer, identity).expect("worker client");
            let mut drifted = baseline.clone();
            (test_case.drift)(&mut drifted);
            let operator = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            for change in test_case.requested {
                change_run(
                    store,
                    RunAuthority::Operator(&operator),
                    &RunChangeRequest {
                        event_id: Uuid::now_v7(),
                        run_id: identity.0,
                        claim_id: None,
                        change,
                    },
                )
                .await
                .expect("a person's request before the worker starts");
            }

            let started = start_worker(&worker, &drifted).await;
            let runs = list_runs(store, (location, "development"), 10)
                .await
                .expect("runs");

            assert!(
                matches!(started, Err(WorkerError::Verification(_))),
                "{}: {started:?}",
                test_case.description
            );
            assert_eq!(
                (runs[0].status, runs[0].status_reason.as_deref()),
                (test_case.expected_status, test_case.expected_reason),
                "{}: the run says why its worker couldn't run it",
                test_case.description
            );
            holder.abort();
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
