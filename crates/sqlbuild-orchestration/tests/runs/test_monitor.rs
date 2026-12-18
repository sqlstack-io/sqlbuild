//! Real scheduler cycles detect silent workers without surrendering their physical write claims.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::json;

use crate::lost_runs::models::StaleClaimTimeout;
use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::change_run_batch::change_run_batch;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::main::execution::heartbeat_run::heartbeat_run;
use crate::runs::main::execution::monitor_runs::monitor_runs;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{
    RunAuthority, RunChange, RunChangeRequest, RunOutcome, RunReasonCode, RunStatus,
};
use crate::scheduler::models::SchedulerState;
use crate::scheduler::tests::contracts::helpers::{acquire_lease, scheduler_cycle};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::errors::ControlError;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::helpers::read_recall_events;
use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::runs::tests::monitor_helpers::{age_heartbeat, monitor_turn_cost, start_run};
use crate::runs::tests::test_types::{
    MonitorBacklogTestCase, MonitorTurnTestCase, RunMonitorTestCase, TransactionFault,
};
use crate::store::tests::fault_helpers::{install_fault, remove_fault};
use crate::store::tests::lease_helpers::{expire_lease, extend_lease_through_test};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_silent_and_live_workers_when_the_scheduler_monitors_then_fenced_atomic_facts_retain_claims_and_allow_recovery()
 {
    let test_cases = [
        RunMonitorTestCase {
            description: "SQLite observes only running workers with expired heartbeats",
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
            description: "PostgreSQL observes only running workers with expired heartbeats",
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
            let launching = claim_next_run(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("launching");
            change_run(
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
            change_run(
                store,
                RunAuthority::Worker {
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
                monitor_runs(store, &lease).await.is_err(),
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
            let (state, observed) = scheduler_cycle(store, SchedulerState::new(holder))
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
            let (state, repeated) = scheduler_cycle(store, state)
                .await
                .expect("repeated monitor");
            assert_eq!(repeated.unresponsive, 0);
            assert_eq!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("no repeated facts"),
                recorded
            );
            let (_, follower) = scheduler_cycle(store, SchedulerState::new(Uuid::now_v7()))
                .await
                .expect("follower");
            assert!(!follower.leader);
            assert_eq!(follower.unresponsive, 0);
            assert!(
                !heartbeat_run(
                    store,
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
            let (_, second_loss) = scheduler_cycle(store, state)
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
                monitor_runs(store, &lease).await,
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
            let waiting = claim_next_run(store, &successor, &BTreeMap::new(), None)
                .await
                .expect("claim after takeover")
                .expect("a run writing a held node is admitted");
            assert_eq!(waiting.request.run_id, Uuid::from_u128(5));
            assert_eq!(
                heartbeat_run(
                    store,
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
            change_run_batch(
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
                (state, cycle) = scheduler_cycle(store, state).await.expect("monitor batch");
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
            "{}: a writer turn marking 100 silent workers' runs issues the statements one marking 10 does",
            test_case.description
        );
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}

#[test]
fn given_a_postgres_writer_held_past_ttl_when_a_worker_heartbeats_then_it_answers_before_release() {
    use crate::scheduler::constants::{LEASE_TTL_SECONDS, RENEW_INTERVAL_SECONDS};
    use crate::store::main::{begin::begin, commit::commit};
    use crate::store::models::TransactionMode;

    run(async {
        let fixture = open_test_store(Backend::Postgres)
            .await
            .expect("PostgreSQL");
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
        let scope = (location, published.snapshot_id);
        let claim = start_run(store, &lease, &request(scope, 1, 0, &["orders"])).await;
        let writer = begin(store, TransactionMode::Write).await.expect("writer");
        let held = Duration::from_secs(LEASE_TTL_SECONDS.unsigned_abs() + 2);
        let heartbeat = async {
            let start = std::time::Instant::now();
            heartbeat_run(
                store,
                (claim.request.run_id, claim.claim_id),
                StaleClaimTimeout::default(),
            )
            .await
            .expect("heartbeat");
            start.elapsed()
        };
        let (elapsed, ()) = tokio::join!(heartbeat, async {
            tokio::time::sleep(held).await;
            commit(writer).await.expect("release writer");
        });
        close_test_store(fixture).await;
        assert!(
            elapsed < Duration::from_secs(RENEW_INTERVAL_SECONDS),
            "heartbeat took {elapsed:?}"
        );
    });
}
