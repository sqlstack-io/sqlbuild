//! Embedded and standalone schedulers share takeover and shutdown semantics.

use std::time::Duration;

use crate::health::models::{ComponentState, ServerHealth};
use crate::health::tests::helpers::read_timed_out;
use crate::scheduler::_helpers::cycle_outcome::next_cycle;
use crate::scheduler::main::_scheduler_cycle::scheduler_cycle;
use crate::scheduler::main::run_scheduler::run_scheduler;
use crate::scheduler::models::{SchedulerRetries, SchedulerState};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::errors::ControlError;
use crate::store::main::migrate_store::migrate_store;
use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::scheduler::tests::contracts::ticks::helpers::snapshot;
use crate::scheduler::tests::contracts::ticks::test_types::{
    FencedLoopTestCase, FencingLauncher, IdleLauncher, RepeatedFenceLauncher,
    RepeatedFenceTestCase, TickTransactionTestCase, TimedOutLoopTestCase, TimeoutStreakTestCase,
    TimingOutLauncher,
};
use crate::store::tests::lease_helpers::expire_lease;
use crate::store::tests::replica_helpers::second_store;
use crate::store::tests::store_helpers::{close_store, close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_postgres_writer_held_past_ttl_when_the_scheduler_blocks_then_the_same_epoch_stays_live()
{
    use crate::scheduler::constants::LEASE_TTL_SECONDS;
    use crate::scheduler::main::renew_lease::renew_lease;
    use crate::store::main::{begin::begin, commit::commit};
    use crate::store::models::TransactionMode;

    run(async {
        let fixture = open_test_store(Backend::Postgres)
            .await
            .expect("PostgreSQL");
        let store = &fixture.store;
        migrate_store(store).await.expect("migrate");
        let (state, _) = scheduler_cycle(store, SchedulerState::new(Uuid::now_v7()))
            .await
            .expect("elect");
        let lease = state.lease.clone().expect("leader");
        let writer = begin(store, TransactionMode::Write).await.expect("writer");
        let (stop, shutdown) = tokio::sync::watch::channel(false);
        let mut running = Box::pin(run_scheduler(store, state, shutdown, IdleLauncher));
        let held = Duration::from_secs(LEASE_TTL_SECONDS.unsigned_abs() + 2);
        tokio::select! {
            result = &mut running => panic!("scheduler stopped: {result:?}"),
            () = tokio::time::sleep(held) => {},
        }
        let renewed = renew_lease(store, &lease).await;
        stop.send(true).expect("shutdown");
        commit(writer).await.expect("release writer");
        running.await.expect("stop scheduler");
        close_test_store(fixture).await;
        assert_eq!(renewed.expect("lease stayed live").epoch, lease.epoch);
    });
}

#[test]
fn given_embedded_and_standalone_schedulers_when_taking_over_then_only_one_drains_due_work_and_idle_shutdown_is_prompt()
 {
    let test_cases = [
        TickTransactionTestCase {
            description: "SQLite scheduler loop",
            backend: Backend::Sqlite,
            expected_ticks: 1,
            expected_runs: 1,
        },
        TickTransactionTestCase {
            description: "PostgreSQL scheduler loop",
            backend: Backend::Postgres,
            expected_ticks: 1,
            expected_runs: 1,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate loop store");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish due schedule");
            let second = second_store(store).await;
            let first_state = SchedulerState::new(Uuid::now_v7());
            let second_state = SchedulerState::new(Uuid::now_v7());
            let (first_state, first) = scheduler_cycle(store, first_state)
                .await
                .expect("initial cycle");
            assert!(first.leader, "{}", test_case.description);
            assert_eq!(first.evaluated, 1);
            assert_eq!(first.ticks, test_case.expected_ticks);
            assert_eq!(first.wait_for, Duration::from_secs(5));
            let (second_state, follower) = scheduler_cycle(&second, second_state)
                .await
                .expect("follower cycle");
            assert!(!follower.leader);
            assert_eq!(follower.ticks, 0);
            expire_lease(store).await;
            let (second_state, successor) = scheduler_cycle(&second, second_state)
                .await
                .expect("takeover cycle");
            assert!(successor.leader);
            assert_eq!(successor.ticks, 0, "takeover never repeats durable work");
            assert!(
                !scheduler_cycle(store, first_state)
                    .await
                    .expect("fenced cycle")
                    .1
                    .leader
            );
            let runs = crate::runs::main::listings::list_runs::list_runs(
                store,
                (location, "development"),
                100,
            )
            .await
            .expect("queued run")
            .runs;
            assert_eq!(runs.len(), test_case.expected_runs);
            let (stop, shutdown) = tokio::sync::watch::channel(false);
            let mut running =
                Box::pin(run_scheduler(&second, second_state, shutdown, IdleLauncher));
            tokio::select! {
                result = &mut running => panic!("loop ended before shutdown: {result:?}"),
                _ = tokio::time::sleep(Duration::from_millis(50)) => {},
            }
            stop.send(true).expect("signal shutdown");
            tokio::time::timeout(Duration::from_secs(2), running)
                .await
                .expect("idle shutdown does not wait for the five-second timer")
                .expect("scheduler exits cleanly");
            close_store(second).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_leader_fenced_mid_cycle_when_the_loop_continues_then_it_rejoins_the_election_instead_of_stopping()
 {
    let test_cases = [
        FencedLoopTestCase {
            description: "SQLite scheduler loop",
            backend: Backend::Sqlite,
            expected_rejoined: true,
        },
        FencedLoopTestCase {
            description: "PostgreSQL scheduler loop",
            backend: Backend::Postgres,
            expected_rejoined: true,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate loop store");
            let mut epochs = Vec::new();
            let (stop, shutdown) = tokio::sync::watch::channel(false);

            let finished = tokio::time::timeout(
                Duration::from_secs(30),
                run_scheduler(
                    store,
                    SchedulerState::new(Uuid::now_v7()),
                    shutdown,
                    FencingLauncher {
                        epochs: &mut epochs,
                        stop: &stop,
                    },
                ),
            )
            .await;

            finished
                .expect("the scheduler stops once it leads again")
                .expect("a fenced leader keeps the scheduler running");
            assert_eq!(
                epochs.windows(2).any(|pair| pair[1] > pair[0]),
                test_case.expected_rejoined,
                "{}: leads again under a newer epoch, polled with {epochs:?}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_cycle_stopped_at_the_statement_limit_when_the_loop_continues_then_it_retries_without_failing_health()
 {
    let test_cases = [
        TimedOutLoopTestCase {
            description: "a write PostgreSQL stopped at its statement limit",
            mode: crate::store::models::TransactionMode::Write,
            expected_outcome: (true, vec![Some(false), Some(false)]),
        },
        TimedOutLoopTestCase {
            description: "a read PostgreSQL stopped at its statement limit",
            mode: crate::store::models::TransactionMode::Read,
            expected_outcome: (true, vec![Some(false), Some(false)]),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(Backend::Postgres).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate loop store");
            let health = crate::health::models::ServerHealth::new("test", true);
            let mut polls = Vec::new();
            let (stop, shutdown) = tokio::sync::watch::channel(false);
            let finished = tokio::time::timeout(
                Duration::from_secs(30),
                run_scheduler(
                    store,
                    SchedulerState::new(Uuid::now_v7()).with_health(health.clone()),
                    shutdown,
                    TimingOutLauncher {
                        mode: test_case.mode,
                        health,
                        polls: &mut polls,
                        stop: &stop,
                    },
                ),
            )
            .await
            .expect("the loop stops once it polls again");
            assert_eq!(
                (finished.is_ok(), polls),
                test_case.expected_outcome,
                "{}: {finished:?}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_cycles_timing_out_between_launcher_failures_when_the_streak_lasts_then_health_says_the_scheduler_is_failing()
 {
    let test_cases = [
        TimeoutStreakTestCase {
            streak: (true, Duration::ZERO),
            description: "timeouts alternating with launcher failures once the streak has lasted its limit",
            cycles: &[
                || {
                    Err(ControlError::Launcher(
                        "the container daemon refused".into(),
                    ))
                },
                || Err(read_timed_out()),
                || {
                    Err(ControlError::Launcher(
                        "the container daemon refused".into(),
                    ))
                },
                || Err(read_timed_out()),
            ],
            expected_failing: vec![false, true, true, true],
        },
        TimeoutStreakTestCase {
            streak: (true, Duration::ZERO),
            description: "a completed cycle clears the failure, and the next timeout starts a streak of its own",
            cycles: &[
                || Err(read_timed_out()),
                || Ok((tokio::time::Instant::now(), true)),
                || Err(read_timed_out()),
            ],
            expected_failing: vec![true, false, true],
        },
        TimeoutStreakTestCase {
            streak: (true, Duration::ZERO),
            description: "a lost lease within the streak leaves the failure showing, as a launcher failure does",
            cycles: &[
                || Err(read_timed_out()),
                || Err(ControlError::Fenced(None)),
                || Err(read_timed_out()),
            ],
            expected_failing: vec![true, true, true],
        },
        TimeoutStreakTestCase {
            description: "fences and timeouts alternating, outside any streak: a timeout keeps the run of fences, so the third fence fails the row",
            streak: (false, Duration::from_secs(600)),
            cycles: &[
                || Err(ControlError::Fenced(None)),
                || Ok((tokio::time::Instant::now(), false)),
                || Err(read_timed_out()),
                || Err(ControlError::Fenced(None)),
                || Ok((tokio::time::Instant::now(), false)),
                || Err(read_timed_out()),
                || Err(ControlError::Fenced(None)),
            ],
            expected_failing: vec![false, false, false, false, false, false, true],
        },
        TimeoutStreakTestCase {
            description: "within a failing streak, the cycle after a fence keeps the streak, so a second fence leaves the row failing",
            streak: (true, Duration::ZERO),
            cycles: &[
                || Err(read_timed_out()),
                || Err(ControlError::Fenced(None)),
                || Ok((tokio::time::Instant::now(), false)),
                || Err(ControlError::Fenced(None)),
            ],
            expected_failing: vec![true, true, true, true],
        },
    ];
    for test_case in test_cases {
        let health = ServerHealth::new("test", true);
        let mut streak = SchedulerRetries {
            timeouts: 3 * u32::from(test_case.streak.0),
            timed_out_since: test_case.streak.0.then(tokio::time::Instant::now),
            failing_after: test_case.streak.1,
            ..SchedulerRetries::default()
        };
        let failing: Vec<bool> = test_case
            .cycles
            .iter()
            .map(|polled| {
                next_cycle(Some(&health), polled(), (&mut IdleLauncher, &mut streak))
                    .expect("the scheduler retries");
                health
                    .state()
                    .scheduler
                    .as_ref()
                    .is_some_and(ComponentState::failing)
            })
            .collect();
        assert_eq!(
            failing, test_case.expected_failing,
            "{}: whether health showed the scheduler failing after each cycle",
            test_case.description
        );
    }
}

#[test]
fn given_the_same_step_fenced_three_times_in_a_row_when_the_loop_retries_then_the_scheduler_row_fails_naming_it_backs_off_and_clears_on_success()
 {
    use crate::health::models::HealthStatus::{Degraded, Healthy};
    let test_cases = [
        RepeatedFenceTestCase {
            description: "SQLite scheduler loop",
            backend: Backend::Sqlite,
            expected_statuses: [Degraded, Healthy, Healthy, Degraded, Healthy],
            expected_reason: "lost its lease 3 times in a row while renewing the scheduler lease; it tries again in 2 s",
            expected_backoff: Duration::from_secs(2),
        },
        RepeatedFenceTestCase {
            description: "PostgreSQL scheduler loop",
            backend: Backend::Postgres,
            expected_statuses: [Degraded, Healthy, Healthy, Degraded, Healthy],
            expected_reason: "lost its lease 3 times in a row while renewing the scheduler lease; it tries again in 2 s",
            expected_backoff: Duration::from_secs(2),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate loop store");
            let health = crate::health::models::ServerHealth::new("test", true);
            let mut polls = Vec::new();
            let (stop, shutdown) = tokio::sync::watch::channel(false);

            tokio::time::timeout(
                Duration::from_secs(30),
                run_scheduler(
                    store,
                    SchedulerState::new(Uuid::now_v7()).with_health(health.clone()),
                    shutdown,
                    RepeatedFenceLauncher {
                        fences: 3,
                        health,
                        polls: &mut polls,
                        stop: &stop,
                    },
                ),
            )
            .await
            .expect("the scheduler stops after the polls")
            .expect("repeated fences keep the scheduler running");

            assert_eq!(
                polls.iter().map(|poll| poll.status).collect::<Vec<_>>(),
                test_case.expected_statuses,
                "{}: the row fails after the third fence and clears after the next success, polled with reasons {:?}",
                test_case.description,
                polls.iter().map(|poll| &poll.reason).collect::<Vec<_>>()
            );
            assert_eq!(
                polls[3].reason.as_deref(),
                Some(test_case.expected_reason),
                "{}",
                test_case.description
            );
            assert!(
                polls[3].at - polls[2].at >= test_case.expected_backoff,
                "{}: waited {:?} after the third fence",
                test_case.description,
                polls[3].at - polls[2].at
            );
            close_test_store(fixture).await;
        });
    }
}
