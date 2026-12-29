//! Real scheduler cycles detect silent snapshot_files without surrendering their physical write claims.

use crate::runs::models::SqlRunHost;
use crate::scheduler::models::ProjectScheduler;
use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::json;

use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{RunChange, RunChangeRequest};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::read_recall_events;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::change_run_batch::change_run_batch;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::execution::monitor_runs::monitor_runs;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunReasonCode;
use dagnet_server::scheduler::models::SchedulerState;
use dagnet_store::store::errors::ControlError;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::lease_helpers::{expire_lease, extend_lease_through_test};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::runs::tests::monitor_helpers::{age_heartbeat, monitor_turn_cost, start_run};
use crate::runs::tests::test_types::{
    LiveWorkerTestCase, MonitorBacklogTestCase, MonitorTurnTestCase, RunMonitorTestCase,
    TransactionFault,
};

#[test]
fn given_a_postgres_writer_held_past_ttl_when_the_scheduler_blocks_then_workers_and_leadership_stay_live()
 {
    use crate::api::tests::helpers::{start_api_with_facts, stop_api};
    use crate::control_store::main::open_server_store::open_server_store;
    use crate::control_store::tests::store_helpers::hold_writer;
    use crate::control_store::tests::store_helpers::release_writer;
    use crate::runs::tests::monitor_helpers::worker_heartbeat;
    use crate::scheduler::tests::contracts::ticks::test_types::IdleLauncher;
    use dagnet_control::scheduler::main::renew_lease::renew_lease;
    use dagnet_server::health::main::health_report::health_report;
    use dagnet_server::health::models::ServerHealth;
    use dagnet_server::scheduler::main::run_scheduler::run_scheduler;
    use dagnet_store::store::models::ControlPool;

    let test_cases = [LiveWorkerTestCase {
        description: "a blocked monitor keeps its epoch and sees fresh worker heartbeats",
        expected_status: RunStatus::Running,
        expected_max_age_ms: 6000,
    }];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(Backend::Postgres).await else {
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
            let health = ServerHealth::new("test", true);
            let server = open_server_store(
                &fixture.address,
                ControlPool {
                    connections: 2,
                    configured: true,
                },
            )
            .await
            .expect("one listener and one writer");
            let api = start_api_with_facts(
                &server,
                Default::default(),
                crate::api::models::ServerFacts {
                    health: health.clone(),
                    ..Default::default()
                },
            )
            .await;
            let (state, _) = SchedulerState::scheduler_cycle::<ProjectScheduler>(
                store,
                SchedulerState::new(Uuid::now_v7()).with_health(health.clone()),
            )
            .await
            .expect("elect");
            let lease = state.lease().cloned().expect("leader");
            let scope = (location, published.snapshot_id);
            let claim = start_run(store, &lease, &request(scope, 1, 0, &["orders"])).await;
            let mut other = request(scope, 2, 0, &["orders"]);
            other.write_set.clear();
            let locked = start_run(store, &lease, &other).await;
            let beat = worker_heartbeat(store, &api.url, &claim).await;
            let waiting = worker_heartbeat(store, &api.url, &locked).await.send();
            let mut writer = hold_writer(&server).await;
            let (locked_at,): (chrono::DateTime<chrono::Utc>,) = sqlx_core::query_as::query_as(
                "SELECT clock_timestamp() FROM sqb_runs WHERE run_id=$1 FOR UPDATE",
            )
            .bind(other.run_id)
            .fetch_one(&mut **writer.transaction().expect("transaction"))
            .await
            .expect("lock the worker row");
            let held_at = chrono::Utc::now();
            let (stop, shutdown) = tokio::sync::watch::channel(false);
            let running = run_scheduler::<ProjectScheduler>(store, state, shutdown, IdleLauncher);
            let worker = async {
                let mut beats = tokio::time::interval(Duration::from_secs(4));
                for _ in 0..=8 {
                    beats.tick().await;
                    let response = beat
                        .try_clone()
                        .expect("request")
                        .timeout(Duration::from_secs(3))
                        .send()
                        .await
                        .expect("heartbeat before release");
                    assert_eq!(
                        response.status(),
                        reqwest::StatusCode::OK,
                        "{}",
                        test_case.description
                    );
                }
                let report = health_report(&health, chrono::Utc::now());
                assert!(
                    report
                        .components
                        .iter()
                        .find(|row| row.component
                            == dagnet_server::health::models::HealthComponent::ControlDatabase)
                        .and_then(|row| row.last_success)
                        .is_some_and(|at| at > held_at + chrono::TimeDelta::seconds(15)),
                    "{}",
                    test_case.description
                );
                assert!(
                    report.writer_held_ms.is_some_and(|ms| ms >= 31000),
                    "{}",
                    test_case.description
                );
                assert!(
                    report
                        .lease_age_ms
                        .is_some_and(|ms| ms < test_case.expected_max_age_ms),
                    "{}",
                    test_case.description
                );
                let renewed = renew_lease(store, &lease).await.expect("same lease");
                assert_eq!(renewed.epoch, lease.epoch, "{}", test_case.description);
                stop.send(true).expect("stop");
                release_writer(writer).await;
            };
            let (result, (), recovered) = tokio::join!(running, worker, waiting);
            result.expect("shutdown");
            assert_eq!(
                recovered.expect("blocked heartbeat").status(),
                reqwest::StatusCode::OK,
                "{}",
                test_case.description
            );
            stop_api(api).await;
            crate::control_store::tests::store_helpers::close_store(server).await;
            let runs = list_runs(store, (location, "development"), 100)
                .await
                .expect("runs")
                .runs;
            assert_eq!(runs.len(), 2, "{}", test_case.description);
            let heard = runs
                .iter()
                .find(|run| run.run_id == other.run_id)
                .expect("locked worker")
                .last_heartbeat_at
                .expect("blocked heartbeat recorded");
            assert!(
                heard >= locked_at && heard < locked_at + chrono::TimeDelta::seconds(15),
                "the worker sent only one heartbeat at the start of the hold: {locked_at} vs {heard}"
            );
            assert!(
                runs.iter()
                    .all(|run| run.status == test_case.expected_status),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_silent_and_live_workers_when_the_scheduler_monitors_then_fenced_atomic_facts_retain_claims_and_allow_recovery()
 {
    let test_cases = [
        RunMonitorTestCase {
            description: "SQLite observes only running snapshot_files with expired heartbeats",
            backend: Backend::Sqlite,
            expected_statuses: [
                RunStatus::Unresponsive,
                RunStatus::Running,
                RunStatus::Launched,
                RunStatus::Failed,
                RunStatus::Queued,
            ],
        },
        RunMonitorTestCase {
            description: "PostgreSQL observes only running snapshot_files with expired heartbeats",
            backend: Backend::Postgres,
            expected_statuses: [
                RunStatus::Unresponsive,
                RunStatus::Running,
                RunStatus::Launched,
                RunStatus::Failed,
                RunStatus::Queued,
            ],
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
            let holder = Uuid::now_v7();
            let lease = acquire_lease(store, (holder, None))
                .await
                .expect("elect")
                .expect("leader");
            let silent = start_run(store, &lease, &request(scope, 1, 0, &["orders"])).await;
            start_run(store, &lease, &request(scope, 2, 0, &["customers"])).await;
            queue(store, &request(scope, 3, 0, &["inventory"])).await;
            let launching = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("launching");
            change_run::<SqlRunHost>(
                store,
                RunAuthority::Scheduler(&lease),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: launching.request.run_id,
                    claim_id: Some(launching.claim_id),
                    change: RunChange::Launched {
                        container_id: Some("orders-worker".into()),
                    },
                },
            )
            .await
            .expect("launcher acknowledges");
            let failed = start_run(store, &lease, &request(scope, 4, 0, &["products"])).await;
            change_run::<SqlRunHost>(
                store,
                RunAuthority::RunProcess {
                    run_id: failed.request.run_id,
                    claim_id: failed.claim_id,
                },
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: failed.request.run_id,
                    claim_id: Some(failed.claim_id),
                    change: RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason: "worker failed".into(),
                        reason_code: None,
                        exit_code: Some(1),
                        help: None,
                    },
                },
            )
            .await
            .expect("terminal run");
            queue(store, &request(scope, 5, 0, &["orders"])).await;
            age_heartbeat(store, silent.request.run_id, 50).await;
            age_heartbeat(store, launching.request.run_id, 50).await;
            let before = read_recall_events(store, 0, 100)
                .await
                .expect("before monitoring");
            let projection = list_runs(store, (location, "development"), 100)
                .await
                .expect("before monitoring")
                .runs;
            let fault = TransactionFault {
                description: "monitor projection failure rolls back the observation",
                table: "sqb_runs",
                operation: "UPDATE",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT,'injected monitor failure')",
                postgres_body: "RAISE EXCEPTION 'injected monitor failure'",
            };
            install_fault(store, &fault).await;
            assert!(
                monitor_runs::<SqlRunHost>(store, &lease).await.is_err(),
                "{}",
                test_case.description
            );
            remove_fault(store, &fault).await;
            assert_eq!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("fact rollback"),
                before
            );
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("projection rollback")
                    .runs,
                projection
            );
            age_heartbeat(store, Uuid::from_u128(2), 5).await;
            expire_lease(store).await;
            let (state, observed) = SchedulerState::scheduler_cycle::<ProjectScheduler>(
                store,
                SchedulerState::new(holder),
            )
            .await
            .expect("monitoring cycle");
            assert_eq!(observed.unresponsive, 1, "{}", test_case.description);
            let statuses: BTreeMap<_, _> = list_runs(store, (location, "development"), 100)
                .await
                .expect("monitored statuses")
                .runs
                .into_iter()
                .map(|record| (record.run_id, record.status))
                .collect();
            assert_eq!(
                std::array::from_fn(|index| statuses[&Uuid::from_u128(index as u128 + 1)]),
                test_case.expected_statuses,
                "{}",
                test_case.description
            );
            let recorded = read_recall_events(store, 0, 100)
                .await
                .expect("observation");
            assert_eq!(recorded.len(), before.len() + 1);
            assert_eq!(
                (
                    &recorded.last().expect("fact")["event_type"],
                    &recorded.last().expect("fact")["severity"]
                ),
                (&json!("run_unresponsive"), &json!("warning")),
                "a run that stopped sending heartbeats is a warning in its log"
            );
            let (state, repeated) =
                SchedulerState::scheduler_cycle::<ProjectScheduler>(store, state)
                    .await
                    .expect("repeated monitor");
            assert_eq!(repeated.unresponsive, 0);
            assert_eq!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("no repeated facts"),
                recorded
            );
            let (_, follower) = SchedulerState::scheduler_cycle::<ProjectScheduler>(
                store,
                SchedulerState::new(Uuid::now_v7()),
            )
            .await
            .expect("follower");
            assert!(!follower.leader);
            assert_eq!(follower.unresponsive, 0);
            assert!(
                !dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (silent.request.run_id, silent.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .expect("worker recovers")
                    .cancel_requested
            );
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("recovered projection")
                    .runs
                    .into_iter()
                    .find(|record| record.run_id == silent.request.run_id)
                    .expect("recovered run")
                    .status,
                RunStatus::Running
            );
            age_heartbeat(store, silent.request.run_id, 50).await;
            let (_, second_loss) =
                SchedulerState::scheduler_cycle::<ProjectScheduler>(store, state)
                    .await
                    .expect("new heartbeat loss");
            assert_eq!(second_loss.unresponsive, 1);
            let events = read_recall_events(store, 0, 100)
                .await
                .expect("successive losses");
            assert_eq!(
                events
                    .iter()
                    .filter(|event| event["event_type"] == "run_unresponsive")
                    .count(),
                2
            );
            assert_eq!(
                events
                    .iter()
                    .filter(|event| event["event_type"] == "run_recovered")
                    .count(),
                1
            );
            expire_lease(store).await;
            assert!(matches!(
                monitor_runs::<SqlRunHost>(store, &lease).await,
                Err(ControlError::Fenced(_))
            ));
            assert_eq!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("fenced monitor"),
                events
            );
            let successor = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("takeover")
                .expect("successor");
            let waiting = claim_next_run::<SqlRunHost>(store, &successor, &BTreeMap::new(), None)
                .await
                .expect("claim after takeover")
                .expect("a run writing a held node is admitted");
            assert_eq!(waiting.request.run_id, Uuid::from_u128(5));
            assert_eq!(
                dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (waiting.request.run_id, waiting.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .expect("waiting heartbeat")
                    .waiting_nodes,
                std::collections::BTreeSet::from(["orders".to_owned()]),
                "write claims remain held after heartbeat loss and takeover"
            );
            let lost = |event: &str, change: RunChange| RunChangeRequest {
                event_id: Uuid::new_v5(&silent.claim_id, event.as_bytes()),
                run_id: silent.request.run_id,
                claim_id: Some(silent.claim_id),
                change,
            };
            change_run_batch::<SqlRunHost>(
                store,
                (
                    RunAuthority::Scheduler(&successor),
                    &[
                        lost(
                            "worker-lost",
                            RunChange::WorkerLost {
                                worker_id: silent.claim_id,
                                last_heartbeat_at: None,
                                exit_code: None,
                            },
                        ),
                        lost(
                            "finished",
                            RunChange::Finished {
                                outcome: RunOutcome::Failed,
                                reason: "worker lost".into(),
                                reason_code: Some(RunReasonCode::WorkerLost),
                                exit_code: None,
                                help: None,
                            },
                        ),
                    ],
                ),
                None,
            )
            .await
            .expect("lost worker");
            assert_eq!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("lost worker facts")
                    .iter()
                    .filter(|event| event["event_type"] == "run_worker_lost")
                    .map(|event| &event["severity"])
                    .collect::<Vec<_>>(),
                [&json!("error")],
                "a lost worker is an error in its run's log"
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_silent_worker_backlog_when_monitoring_then_bounded_transactions_continue_immediately_until_drained()
 {
    let test_cases = [
        MonitorBacklogTestCase {
            description: "SQLite drains more than one monitor page",
            backend: Backend::Sqlite,
            run_count: 105,
            expected_batches: [100, 5, 0],
        },
        MonitorBacklogTestCase {
            description: "PostgreSQL drains more than one monitor page",
            backend: Backend::Postgres,
            run_count: 105,
            expected_batches: [100, 5, 0],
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
            let holder = Uuid::now_v7();
            let elected = acquire_lease(store, (holder, None))
                .await
                .expect("elect")
                .expect("leader");
            let lease = extend_lease_through_test(store, elected).await;
            for index in 0..test_case.run_count {
                let mut input = request(
                    (location, published.snapshot_id),
                    index as u128 + 1,
                    0,
                    &["orders"],
                );
                input.write_set.clear();
                start_run(store, &lease, &input).await;
                age_heartbeat(store, input.run_id, 50).await;
            }
            expire_lease(store).await;
            let mut state = SchedulerState::new(holder);
            let mut batches = Vec::new();
            for expected in test_case.expected_batches {
                let cycle;
                (state, cycle) = SchedulerState::scheduler_cycle::<ProjectScheduler>(store, state)
                    .await
                    .expect("monitor batch");
                batches.push(cycle.unresponsive);
                assert_eq!(
                    cycle.wait_for,
                    if expected == 100 {
                        Duration::ZERO
                    } else {
                        Duration::from_secs(5)
                    }
                );
            }
            assert_eq!(
                batches, test_case.expected_batches,
                "{}",
                test_case.description
            );
            let events = read_recall_events(store, 0, 1000)
                .await
                .expect("monitor facts");
            assert_eq!(
                events
                    .iter()
                    .filter(|event| event["event_type"] == "run_unresponsive")
                    .count(),
                test_case.run_count
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_10_or_100_silent_workers_when_monitoring_then_each_writer_turn_issues_the_same_statements()
{
    let test_cases = [
        MonitorTurnTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            stale: (10, 100),
            expected_marked: (10, 100),
        },
        MonitorTurnTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            stale: (10, 100),
            expected_marked: (10, 100),
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let ((few, few_per_turn), (many, many_per_turn)) = run(async {
            (
                monitor_turn_cost(test_case.backend, test_case.stale.0).await,
                monitor_turn_cost(test_case.backend, test_case.stale.1).await,
            )
        });
        assert_eq!(
            (few, many),
            test_case.expected_marked,
            "{}: one pass marks every silent worker up to its batch",
            test_case.description
        );
        assert_eq!(
            many_per_turn, few_per_turn,
            "{}: a writer turn marking 100 silent snapshot_files' runs issues the statements one marking 10 does",
            test_case.description
        );
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
