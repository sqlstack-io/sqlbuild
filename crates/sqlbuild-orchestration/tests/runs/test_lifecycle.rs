use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use crate::platform::models::RunFailureEvent;
use crate::platform::types::PlatformEvent;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{RunChange, RunChangeRequest, RunTrigger, RunTriggerKind};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::read_recall_events;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::execution::run_verdict::run_verdict;
use dagnet_server::runs::main::lifecycle::list_run_nodes::list_run_nodes;
use dagnet_server::runs::main::liveness::observe_run::observe_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunNodeFailure;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunKind};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::Parameter;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::lease_helpers::expire_lease;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::claim_helpers::holders;
use crate::runs::tests::helpers::{queue, request, rows, snapshot};
use crate::runs::tests::test_types::{RunLifecycleTestCase, RunVerdictTestCase, TransactionFault};

#[test]
fn given_a_claimed_worker_when_reports_are_retried_and_fail_between_writes_then_facts_outcomes_and_claims_are_atomic()
 {
    let test_cases = [
        RunLifecycleTestCase {
            description: "SQLite preserves facts, outcomes and claims through worker failures",
            backend: Backend::Sqlite,
            expected_status: RunStatus::Failed,
        },
        RunLifecycleTestCase {
            description: "PostgreSQL preserves facts, outcomes and claims through worker failures",
            backend: Backend::Postgres,
            expected_status: RunStatus::Failed,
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
            let scope = (location, published.snapshot_id);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            queue(store, &request(scope, 1, 2, &["customers", "orders"])).await;
            queue(store, &request(scope, 2, 1, &["customers", "orders"])).await;
            let limits = BTreeMap::new();
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("available");
            let worker = RunAuthority::RunProcess {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            };
            let started = RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: claim.request.run_id,
                claim_id: Some(claim.claim_id),
                change: RunChange::Started,
            };
            let other_worker = RunAuthority::RunProcess {
                run_id: Uuid::from_u128(2),
                claim_id: Uuid::now_v7(),
            };
            let operator = AuditContext {
                actor: "test-operator".into(),
                granting_role: "operator".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            assert!(
                change_run::<SqlRunHost>(store, other_worker, &started)
                    .await
                    .is_err()
            );
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &started)
                    .await
                    .is_err()
            );
            assert!(
                change_run::<SqlRunHost>(store, worker, &started)
                    .await
                    .expect("worker can start before launcher acknowledgement")
            );
            assert!(
                !change_run::<SqlRunHost>(store, worker, &started)
                    .await
                    .expect("identical retry")
            );
            let launched = RunChangeRequest {
                event_id: Uuid::now_v7(),
                change: RunChange::Launched {
                    container_id: Some("synthetic-orders-worker".into()),
                },
                ..started.clone()
            };
            change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &launched)
                .await
                .expect("late launcher acknowledgement");
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("runs")
                    .runs
                    .iter()
                    .find(|run| run.run_id == claim.request.run_id)
                    .expect("started run")
                    .status,
                RunStatus::Running
            );
            let launch_failed = RunChangeRequest {
                event_id: Uuid::now_v7(),
                change: RunChange::LaunchFailed {
                    code: "docker_launch_failed".into(),
                },
                ..started.clone()
            };
            assert!(
                change_run::<SqlRunHost>(store, worker, &launch_failed)
                    .await
                    .is_err()
            );
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &launch_failed)
                    .await
                    .is_err()
            );
            let wrong_claim = RunChangeRequest {
                claim_id: Some(Uuid::now_v7()),
                ..launch_failed.clone()
            };
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &wrong_claim)
                    .await
                    .is_err()
            );
            let before_launch_failure = read_recall_events(store, 0, 100)
                .await
                .expect("before launch failure");
            let fault = TransactionFault {
                description: "platform launch observation must commit with its run fact",
                table: "recall_events",
                operation: "INSERT",
                condition: "WHEN NEW.event_type='platform_launch_failed'",
                sqlite_body: "SELECT RAISE(ABORT,'injected launch observation failure')",
                postgres_body: "RAISE EXCEPTION 'injected launch observation failure'",
            };
            install_fault(store, &fault).await;
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &launch_failed)
                    .await
                    .is_err()
            );
            remove_fault(store, &fault).await;
            assert_eq!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("rolled back launch fact"),
                before_launch_failure
            );
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &launch_failed)
                    .await
                    .expect("launch observation")
            );
            assert!(
                !change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &launch_failed)
                    .await
                    .expect("idempotent retry")
            );
            let observations: Vec<_> = read_recall_events(store, 0, 100)
                .await
                .expect("health facts")
                .into_iter()
                .filter(|row| row["event_type"] == "platform_launch_failed")
                .collect();
            assert_eq!(observations.len(), 1);
            let platform: PlatformEvent =
                serde_json::from_value(observations[0]["payload"]["platform"].clone())
                    .expect("typed launch failure");
            assert_eq!(
                platform,
                PlatformEvent::LaunchFailed {
                    run_id: started.run_id,
                    claim_id: claim.claim_id,
                    code: "docker_launch_failed".into()
                }
            );
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("live run")
                    .runs
                    .into_iter()
                    .find(|run| run.run_id == started.run_id)
                    .expect("original run")
                    .status,
                RunStatus::Running
            );
            assert_eq!(
                holders(store).await,
                BTreeMap::from([("customers".to_owned(), 1), ("orders".to_owned(), 1)]),
                "physical ownership retained"
            );
            let success = RunChangeRequest {
                event_id: Uuid::now_v7(),
                change: RunChange::Finished {
                    outcome: RunOutcome::Success,
                    reason: "worker complete".into(),
                    reason_code: None,
                    exit_code: Some(0),
                    help: None,
                },
                ..started.clone()
            };
            assert!(
                change_run::<SqlRunHost>(store, worker, &success)
                    .await
                    .is_err(),
                "unfinished nodes cannot be marked successful"
            );
            for (node, outcome) in [
                ("customers", NodeOutcome::Success),
                ("orders", NodeOutcome::Failed),
            ] {
                let node_start = RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    change: RunChange::NodeStarted {
                        node_key: node.into(),
                    },
                    ..started.clone()
                };
                change_run::<SqlRunHost>(store, worker, &node_start)
                    .await
                    .expect("node started");
                let completed = RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    change: RunChange::NodeFinished {
                        node_key: node.into(),
                        outcome,
                        rows_affected: Some(17),
                        table_rows: None,
                        no_change_reason: None,
                        error_code: (outcome == NodeOutcome::Failed).then(|| "E100".into()),
                        skipped_because_of: None,
                        error_message: None,
                        phase: None,
                        action: None,
                        warnings: Vec::new(),
                        soft_skip: false,
                    },
                    ..started.clone()
                };
                let before_nodes = list_run_nodes::<SqlRunHost>(store, started.run_id)
                    .await
                    .expect("node before fault");
                let before_events = read_recall_events(store, 0, 100)
                    .await
                    .expect("events before node fault");
                for table in ["sqb_run_nodes", "sqb_runs"] {
                    let point = TransactionFault {
                        description: "node projection and counter failure",
                        table,
                        operation: "UPDATE",
                        condition: "",
                        sqlite_body: "SELECT RAISE(ABORT,'injected node failure')",
                        postgres_body: "RAISE EXCEPTION 'injected node failure'",
                    };
                    install_fault(store, &point).await;
                    assert!(
                        change_run::<SqlRunHost>(store, worker, &completed)
                            .await
                            .is_err(),
                        "{} at {table}",
                        point.description
                    );
                    remove_fault(store, &point).await;
                    assert_eq!(
                        list_run_nodes::<SqlRunHost>(store, started.run_id)
                            .await
                            .expect("node rollback"),
                        before_nodes
                    );
                    assert_eq!(
                        read_recall_events(store, 0, 100)
                            .await
                            .expect("node fact rollback"),
                        before_events
                    );
                }
                assert!(
                    change_run::<SqlRunHost>(store, worker, &completed)
                        .await
                        .expect("node completed")
                );
                assert!(
                    !change_run::<SqlRunHost>(store, worker, &completed)
                        .await
                        .expect("node report retry")
                );
            }
            assert!(
                change_run::<SqlRunHost>(store, worker, &success)
                    .await
                    .is_err(),
                "mixed node outcomes fail the run, not succeed it"
            );
            let failed = RunChangeRequest {
                event_id: Uuid::now_v7(),
                change: RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "independent customer work completed".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                },
                ..started.clone()
            };
            let before = read_recall_events(store, 0, 100)
                .await
                .expect("before terminal");
            for (table, operation) in [
                ("recall_events", "INSERT"),
                ("sqb_runs", "UPDATE"),
                ("sqb_write_claims", "DELETE"),
            ] {
                let point = TransactionFault {
                    description: "terminal transaction failure",
                    table,
                    operation,
                    condition: "",
                    sqlite_body: "SELECT RAISE(ABORT,'injected terminal failure')",
                    postgres_body: "RAISE EXCEPTION 'injected terminal failure'",
                };
                install_fault(store, &point).await;
                assert!(
                    change_run::<SqlRunHost>(store, worker, &failed)
                        .await
                        .is_err(),
                    "{} at {table} must roll back the complete transition",
                    point.description
                );
                remove_fault(store, &point).await;
                assert_eq!(
                    read_recall_events(store, 0, 100)
                        .await
                        .expect("rolled back event"),
                    before
                );
                assert_eq!(
                    holders(store).await,
                    BTreeMap::from([("customers".to_owned(), 1), ("orders".to_owned(), 1)]),
                    "claims retained"
                );
            }
            let unresponsive = RunChangeRequest {
                event_id: Uuid::now_v7(),
                change: RunChange::Unresponsive,
                ..started.clone()
            };
            change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &unresponsive)
                .await
                .expect("monitor records loss of heartbeat");
            assert!(
                !dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (started.run_id, claim.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .expect("heartbeat recovers the worker")
                    .cancel_requested
            );
            assert!(
                dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (started.run_id, Uuid::now_v7()),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .is_err(),
                "another claim cannot report this run alive"
            );
            let cancel = RunChangeRequest {
                event_id: Uuid::now_v7(),
                change: RunChange::CancelRequested {
                    actor: "test-operator".into(),
                    reason: "Stop the orders build".into(),
                },
                ..started.clone()
            };
            assert!(
                change_run::<SqlRunHost>(store, worker, &cancel)
                    .await
                    .is_err(),
                "snapshot_files cannot impersonate operators"
            );
            for (node_key, grace_seconds) in [("orders", 600), ("customers", 30)] {
                let stopping = RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    change: RunChange::NodeStopping {
                        node_key: node_key.into(),
                        grace_seconds,
                    },
                    ..started.clone()
                };
                change_run::<SqlRunHost>(store, worker, &stopping)
                    .await
                    .expect("worker reports a stopping step");
            }
            let reported_at = chrono::Utc::now();
            let stopping_until = observe_run::<RunChangeRequest>(store, started.run_id)
                .await
                .expect("observe the stopping run")
                .stopping_until
                .expect("a server stopping its snapshot_files waits for their stopping steps' grace");
            let left = (stopping_until - reported_at).num_seconds();
            assert!(
                (590..=600).contains(&left),
                "the longest grace decides, not the latest report: {left}s left"
            );
            change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &cancel)
                .await
                .expect("record cancellation");
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("cancelled run")
                    .runs
                    .into_iter()
                    .find(|run| run.run_id == started.run_id)
                    .expect("cancelled run")
                    .stopping_until,
                Some(stopping_until),
                "the run page shows the deadline the supervisor waits for"
            );
            assert!(
                dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (started.run_id, claim.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .expect("heartbeat reports pending cancellation")
                    .cancel_requested
            );
            assert_eq!(
                holders(store).await,
                BTreeMap::from([("customers".to_owned(), 1), ("orders".to_owned(), 1)]),
                "cancel request does not release an executing run's claims"
            );
            assert!(
                change_run::<SqlRunHost>(store, worker, &failed)
                    .await
                    .expect("terminal report atomically releases claims")
            );
            assert!(holders(store).await.is_empty());
            assert!(
                !change_run::<SqlRunHost>(store, worker, &failed)
                    .await
                    .expect("terminal retry after liveness cleanup")
            );
            let mut changed = failed.clone();
            changed.change = RunChange::Finished {
                outcome: RunOutcome::Success,
                reason: "changed retry".into(),
                reason_code: None,
                exit_code: Some(0),
                help: None,
            };
            assert!(
                change_run::<SqlRunHost>(store, worker, &changed)
                    .await
                    .is_err(),
                "same event ID cannot change its content"
            );
            assert!(
                dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (started.run_id, claim.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .is_err(),
                "terminal runs cannot be revived by a late heartbeat"
            );
            let projected = list_runs(store, (location, "development"), 100)
                .await
                .expect("terminal projection")
                .runs
                .into_iter()
                .find(|run| run.run_id == started.run_id)
                .expect("original run");
            assert_eq!(
                projected.status, test_case.expected_status,
                "{}",
                test_case.description
            );
            assert_eq!(
                projected.node_counts_json,
                BTreeMap::from([("success".into(), 1), ("failed".into(), 1)])
            );
            let nodes = list_run_nodes::<SqlRunHost>(store, started.run_id)
                .await
                .expect("node evidence");
            assert_eq!(nodes[0].node_key, "customers");
            assert_eq!(nodes[0].status, "success");
            assert_eq!(nodes[0].rows_affected, Some(17));
            assert_eq!(nodes[1].error_code.as_deref(), Some("E100"));
            let failures: Vec<PlatformEvent> = read_recall_events(store, 0, 100)
                .await
                .expect("run failure facts")
                .into_iter()
                .filter(|row| row["event_type"] == "platform_run_failed")
                .map(|row| {
                    serde_json::from_value(row["payload"]["platform"].clone())
                        .expect("typed run failure")
                })
                .collect();
            let [PlatformEvent::RunFailed(failure)] = failures.as_slice() else {
                panic!(
                    "a run with a failed node publishes one failure event, surviving rolled-back attempts and retries: {failures:?}"
                );
            };
            let RunFailureEvent {
                run_id,
                run_kind,
                job_key,
                location_id,
                outcome,
                url,
                trigger,
                started_at,
                ended_at,
                duration_ms,
                error,
                failed_nodes,
                failed_node_count,
                failed_audits,
                failed_audit_count,
                succeeded_node_count,
                skipped_nodes,
                skipped_node_count,
                ..
            } = failure.as_ref();
            assert_eq!(
                (
                    *run_id,
                    *run_kind,
                    job_key.as_deref(),
                    *location_id,
                    *outcome
                ),
                (
                    started.run_id,
                    RunKind::Adhoc,
                    None,
                    location,
                    RunOutcome::Failed
                )
            );
            assert_eq!(
                failed_nodes,
                &vec![RunNodeFailure {
                    node_key: "orders".into(),
                    error_code: Some("E100".into()),
                    message: None,
                    path: None,
                    phase: None,
                    warnings: Vec::new(),
                    url: None,
                    logs_url: None,
                }],
                "no origin, no links"
            );
            assert_eq!(
                (
                    *failed_node_count,
                    *succeeded_node_count,
                    *skipped_node_count
                ),
                (1, 1, 0)
            );
            assert!(
                skipped_nodes.is_empty() && failed_audits.is_empty() && *failed_audit_count == 0
            );
            assert_eq!(*error, None, "a failed node says why the run failed");
            assert_eq!(*url, None);
            assert_eq!(
                *trigger,
                RunTrigger {
                    kind: RunTriggerKind::Manual,
                    name: None,
                    person: None
                },
                "an operator's ad-hoc run, by no known person"
            );
            assert!(started_at.is_some() && ended_at.is_some());
            assert_eq!(
                *duration_ms,
                started_at
                    .zip(*ended_at)
                    .map(|(start, end)| (end - start).num_milliseconds())
            );
            let late_failure = RunChangeRequest {
                event_id: Uuid::now_v7(),
                ..launch_failed.clone()
            };
            let before_late = read_recall_events(store, 0, 100)
                .await
                .expect("terminal facts");
            let expiry = TransactionFault {
                description: "late launch observation loses leadership before commit",
                sqlite_body: "UPDATE sqb_scheduler_lease SET expires_at='2000-01-01T00:00:00.000000Z'",
                postgres_body: "UPDATE sqb_scheduler_lease SET expires_at='2000-01-01T00:00:00.000000Z'",
                ..fault
            };
            for (point, fenced) in [(&fault, false), (&expiry, true)] {
                install_fault(store, point).await;
                let failed =
                    change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &late_failure)
                        .await;
                let error = failed.expect_err(point.description);
                assert_eq!(
                    matches!(error, ControlError::Fenced(_)),
                    fenced,
                    "{}",
                    point.description
                );
                remove_fault(store, point).await;
                assert_eq!(
                    read_recall_events(store, 0, 100)
                        .await
                        .expect("terminal rollback"),
                    before_late
                );
            }
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &late_failure)
                    .await
                    .expect("late observation")
            );
            assert!(
                !change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &late_failure)
                    .await
                    .expect("late retry")
            );
            assert!(
                change_run::<SqlRunHost>(store, worker, &late_failure)
                    .await
                    .is_err()
            );
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &late_failure)
                    .await
                    .is_err()
            );
            for invalid in [
                RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    claim_id: Some(Uuid::now_v7()),
                    ..late_failure.clone()
                },
                RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    claim_id: None,
                    ..late_failure.clone()
                },
                RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: Uuid::from_u128(2),
                    ..late_failure.clone()
                },
                RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: Uuid::from_u128(2),
                    claim_id: Some(Uuid::new_v5(&Uuid::from_u128(2), b"run_claimed")),
                    ..late_failure.clone()
                },
                RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    ..started.clone()
                },
                RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    ..launched.clone()
                },
            ] {
                assert!(
                    change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &invalid)
                        .await
                        .is_err(),
                    "terminal authority remains narrow: {invalid:?}"
                );
            }
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("unchanged terminal projection")
                    .runs
                    .into_iter()
                    .find(|run| run.run_id == started.run_id)
                    .expect("original run"),
                projected
            );
            let recorded = read_recall_events(store, 0, 100)
                .await
                .expect("late fact pair");
            assert_eq!(
                recorded
                    .iter()
                    .filter(|row| row["event_type"] == "platform_launch_failed")
                    .count(),
                2
            );
            expire_lease(store).await;
            assert!(
                matches!(
                    change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &late_failure)
                        .await,
                    Err(ControlError::Fenced(_))
                ),
                "even duplicate observations require a live leader"
            );
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect successor")
                .expect("successor");
            let following = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim following run")
                .expect("released capacity");
            assert_eq!(following.request.run_id, Uuid::from_u128(2));
            assert!(
                dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (following.request.run_id, following.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .expect("following heartbeat")
                    .waiting_nodes
                    .is_empty(),
                "the released nodes are free, so the following run waits for none"
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_unclaimed_work_when_an_operator_cancels_then_a_terminal_fact_prevents_launch_and_preserves_the_actor()
 {
    let test_cases = [
        RunLifecycleTestCase {
            description: "SQLite cancellation before launch preserves the operator and terminal fact",
            backend: Backend::Sqlite,
            expected_status: RunStatus::Cancelled,
        },
        RunLifecycleTestCase {
            description: "PostgreSQL cancellation before launch preserves the operator and terminal fact",
            backend: Backend::Postgres,
            expected_status: RunStatus::Cancelled,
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
            queue(
                store,
                &request((location, published.snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let request = RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: Uuid::from_u128(1),
                claim_id: None,
                change: RunChange::CancelRequested {
                    actor: "test-operator".into(),
                    reason: "Cancel queued orders".into(),
                },
            };
            let operator = AuditContext {
                actor: "test-operator".into(),
                granting_role: "operator".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let other = AuditContext {
                actor: "another-operator".into(),
                ..operator.clone()
            };
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Operator(&other), &request)
                    .await
                    .is_err()
            );
            let before_events = read_recall_events(store, 0, 100)
                .await
                .expect("facts before audit failure");
            let point = TransactionFault {
                description: "cancellation audit failure rolls back terminal facts and projections",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT,'injected cancellation audit failure')",
                postgres_body: "RAISE EXCEPTION 'injected cancellation audit failure'",
            };
            install_fault(store, &point).await;
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &request)
                    .await
                    .is_err(),
                "{}",
                point.description
            );
            remove_fault(store, &point).await;
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("cancel rollback")
                    .runs
                    .remove(0)
                    .status,
                RunStatus::Queued
            );
            assert_eq!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("fact rollback"),
                before_events
            );
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &request)
                    .await
                    .expect("cancel before launch")
            );
            assert!(
                !change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &request)
                    .await
                    .expect("retry cancellation")
            );
            let mut changed = request.clone();
            changed.change = RunChange::CancelRequested {
                actor: operator.actor.clone(),
                reason: "Different cancellation reason".into(),
            };
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &changed)
                    .await
                    .is_err(),
                "retry identity includes the cancellation reason"
            );
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            assert!(
                claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                    .await
                    .expect("cancelled work cannot launch")
                    .is_none()
            );
            let projected = list_runs(store, (location, "development"), 100)
                .await
                .expect("cancelled projection")
                .runs
                .remove(0);
            assert_eq!(
                projected.status, test_case.expected_status,
                "{}",
                test_case.description
            );
            assert_eq!(
                projected.node_counts_json,
                BTreeMap::from([("cancelled".into(), 1)])
            );
            let events = read_recall_events(store, 0, 100)
                .await
                .expect("immutable cancellation facts");
            assert_eq!(
                events
                    .iter()
                    .map(|row| row["event_type"].as_str().expect("type"))
                    .collect::<Vec<_>>(),
                [
                    "run_requested",
                    "run_queued",
                    "run_cancel_requested",
                    "run_terminated"
                ]
            );
            assert_eq!(
                events[2]["payload"]["change"]["change"]["actor"],
                "test-operator"
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_node_facts_when_a_worker_finishes_then_the_server_accepts_only_the_outcome_the_worker_derives()
 {
    let test_cases = [
        RunVerdictTestCase {
            description: "an asset that skipped itself leaves the run successful",
            run_number: 10,
            nodes: [
                ("customers", NodeOutcome::Success, None),
                ("orders", NodeOutcome::Skipped, None),
            ],
            expected_outcome: RunOutcome::Success,
            expected_reason: None,
            expected_refused: RunOutcome::Warn,
        },
        RunVerdictTestCase {
            description: "a node skipped below one that skipped itself leaves the run successful",
            run_number: 11,
            nodes: [
                ("customers", NodeOutcome::Skipped, None),
                ("orders", NodeOutcome::Skipped, Some("customers")),
            ],
            expected_outcome: RunOutcome::Success,
            expected_reason: None,
            expected_refused: RunOutcome::Warn,
        },
        RunVerdictTestCase {
            description: "a node a failed sibling member blocked fails the run and names the blocker",
            run_number: 12,
            nodes: [
                ("customers", NodeOutcome::Success, None),
                ("orders", NodeOutcome::Skipped, Some("inventory")),
            ],
            expected_outcome: RunOutcome::Failed,
            expected_reason: Some("orders was blocked by inventory, which failed"),
            expected_refused: RunOutcome::Success,
        },
    ];
    run(async {
        let Some(fixture) = open_test_store(Backend::Sqlite).await else {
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
        let lease = acquire_lease(store, (Uuid::now_v7(), None))
            .await
            .expect("elect")
            .expect("leader");
        for test_case in &test_cases {
            queue(
                store,
                &request(
                    (location, published.snapshot_id),
                    test_case.run_number,
                    1,
                    &["customers", "orders"],
                ),
            )
            .await;
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("available");
            let worker = RunAuthority::RunProcess {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            };
            let report = |change| RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: claim.request.run_id,
                claim_id: Some(claim.claim_id),
                change,
            };
            change_run::<SqlRunHost>(store, worker, &report(RunChange::Started))
                .await
                .expect("started");
            for (node, outcome, cause) in test_case.nodes {
                change_run::<SqlRunHost>(
                    store,
                    worker,
                    &report(RunChange::NodeFinished {
                        node_key: node.into(),
                        outcome,
                        rows_affected: None,
                        table_rows: None,
                        no_change_reason: None,
                        error_code: None,
                        skipped_because_of: cause.map(str::to_owned),
                        error_message: None,
                        phase: None,
                        action: None,
                        warnings: Vec::new(),
                        soft_skip: false,
                    }),
                )
                .await
                .expect("node finished");
            }
            let facts: BTreeMap<String, (NodeOutcome, Option<String>)> = test_case
                .nodes
                .iter()
                .map(|(node, outcome, cause)| {
                    ((*node).to_owned(), (*outcome, cause.map(str::to_owned)))
                })
                .collect();
            let (outcome, reason) = run_verdict(&facts, &std::collections::BTreeSet::new());
            assert_eq!(
                (outcome, reason.as_deref()),
                (test_case.expected_outcome, test_case.expected_reason),
                "{}",
                test_case.description
            );
            let finished = |outcome| {
                report(RunChange::Finished {
                    outcome,
                    reason: reason.clone().unwrap_or_else(|| "completed".into()),
                    reason_code: None,
                    exit_code: Some(0),
                    help: None,
                })
            };
            assert!(
                change_run::<SqlRunHost>(store, worker, &finished(test_case.expected_refused))
                    .await
                    .is_err(),
                "{}: the server refuses {:?}",
                test_case.description,
                test_case.expected_refused
            );
            change_run::<SqlRunHost>(store, worker, &finished(outcome))
                .await
                .unwrap_or_else(|error| {
                    panic!(
                        "{}: the server refused {outcome:?}: {error}",
                        test_case.description
                    )
                });
            let stored = rows(
                store,
                "SELECT status, status_reason FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(claim.request.run_id)],
            )
            .await;
            assert_eq!(
                (
                    stored[0]["status"].as_str(),
                    stored[0]["status_reason"].as_str()
                ),
                (
                    Some(test_case.expected_outcome.as_str()),
                    Some(test_case.expected_reason.unwrap_or("completed"))
                ),
                "{}",
                test_case.description
            );
        }
        close_test_store(fixture).await;
    });
}
