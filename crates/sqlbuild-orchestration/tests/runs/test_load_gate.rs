//! A production-sized job group run on PostgreSQL behind network latency, with simulated snapshot_files reporting and `/api/health` polled, ends cleanly without pool exhaustion, a fence or a late heartbeat while its location restarts and reconciles its warehouse history, and a person's cancel midway stops it promptly: waiting members are cancelled, running ones stop at their next heartbeat, and nothing is left open. It runs only where `SQLBUILD_TEST_LOAD_GATE` names its size: `pull_request` for the slice pull requests run, `nightly` for the production size.

use std::time::Instant;

use chrono::TimeDelta;

use crate::api::tests::recall_delivery_helpers::seed_ended_runs;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::models::SqlRunHost;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::load_gate_helpers::measured_in_own_process;
use crate::runs::tests::load_gate_helpers::{analyze_recall, sequential_recall_scans};
use crate::runs::tests::load_gate_test_types::LoadScenario;
use crate::runs::tests::test_types::{
    LoadCancelTestCase, LoadGateTestCase, RecallHistoryGateTestCase,
};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::runs::main::recall_delivery::recall_deliveries_in::recall_deliveries_in;
use dagnet_server::runs::models::RecallDeliveryWindow;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::TransactionMode;

/// Selects which size of the scenario runs; unset, none does.
const GATE_VARIABLE: &str = "SQLBUILD_TEST_LOAD_GATE";

#[test]
fn given_a_production_sized_group_on_postgresql_behind_latency_when_simulated_workers_run_it_then_it_ends_cleanly_without_pool_exhaustion_fences_or_late_heartbeats()
 {
    let test_cases = [
        LoadGateTestCase {
            description: "20 members on 1,000 nodes, 8 snapshot_files, 2.5 ms each way",
            gate: "pull_request",
            scenario: LoadScenario {
                nodes: 1_000,
                members: 20,
                layer_width: 5,
                snapshot_files: 8,
                node_work_ms: 20,
                latency_us: 2_500,
                cancel_after_ms: None,
                history_builds: 7,
                restart_after_ms: Some(30_000),
            },
            expected_slowest_health_ms_at_most: 1_000,
            expected_finalised_ms_at_most: 10_000,
            expected_history: (7_000, 200, 200, 7_000),
        },
        LoadGateTestCase {
            description: "66 members on 5,016 nodes, 16 snapshot_files, 2.5 ms each way",
            gate: "nightly",
            scenario: LoadScenario {
                nodes: 5_016,
                members: 66,
                layer_width: 11,
                snapshot_files: 16,
                node_work_ms: 20,
                latency_us: 2_500,
                cancel_after_ms: None,
                history_builds: 7,
                restart_after_ms: Some(30_000),
            },
            expected_slowest_health_ms_at_most: 1_000,
            expected_finalised_ms_at_most: 10_000,
            expected_history: (35_112, 1_004, 1_004, 35_112),
        },
    ];
    let gate = std::env::var(GATE_VARIABLE).unwrap_or_default();
    for test_case in test_cases {
        let true = test_case.gate == gate else {
            continue;
        };
        let observed = measured_in_own_process(
            concat!(
                module_path!(),
                "::given_a_production_sized_group_on_postgresql_behind_latency_when_simulated_workers_run_it_then_it_ends_cleanly_without_pool_exhaustion_fences_or_late_heartbeats"
            ),
            test_case.scenario,
        )
        .expect("SQLBUILD_TEST_LOAD_GATE needs SQLBUILD_TEST_CONTROL_POSTGRES_URL");
        eprintln!("{}: {observed:?}", test_case.description);
        let members = test_case.scenario.members as u64;
        let nodes = (test_case.scenario.nodes / test_case.scenario.members) as u64 * members;
        assert_eq!(
            (
                observed.group_status.as_str(),
                observed.members_succeeded,
                observed.nodes_succeeded,
                observed.left_open,
            ),
            ("success", members, nodes, 0),
            "{}: the group, every member and every node succeed, and nothing is left open: {observed:?}",
            test_case.description
        );
        assert_eq!(
            (
                observed.fences,
                observed.pool_timeouts,
                observed.control_database_failures,
                observed.unresponsive,
                observed.failures.len(),
            ),
            (0, 0, 0, 0, 0),
            "{}: no fence, pool timeout, control database failure, late heartbeat or worker failure: {observed:?}",
            test_case.description
        );
        assert!(
            observed.health_answers > 0
                && observed.slowest_health_ms <= test_case.expected_slowest_health_ms_at_most,
            "{}: /api/health answered {} times, the slowest in {} ms",
            test_case.description,
            observed.health_answers,
            observed.slowest_health_ms
        );
        assert!(
            observed.finalised_ms <= test_case.expected_finalised_ms_at_most,
            "{}: the group ended {} ms after its last member",
            test_case.description,
            observed.finalised_ms
        );
        let synced = observed
            .location_sync
            .expect("the restarted location's sync ended");
        assert!(
            test_case.scenario.restart_after_ms.unwrap_or_default() + synced.sync_ms
                < observed.wall_ms,
            "{}: the location's restart and sync ran while the group did: {observed:?}",
            test_case.description
        );
        assert_eq!(
            (
                synced.held,
                synced.sent,
                synced.removed,
                observed.mirrored_builds
            ),
            test_case.expected_history,
            "{}: the restarted location read every mirrored build, sent only the new ones and removed the gone ones: {observed:?}",
            test_case.description
        );
    }
}

#[test]
fn given_a_production_sized_group_running_under_load_when_a_person_cancels_it_then_it_stops_promptly_and_nothing_is_left_open()
 {
    let test_cases = [LoadCancelTestCase {
        description: "the pull-request slice cancelled 20 s in, while its first layer builds",
        gate: "pull_request",
        scenario: LoadScenario {
            nodes: 1_000,
            members: 20,
            layer_width: 5,
            snapshot_files: 8,
            node_work_ms: 20,
            latency_us: 2_500,
            cancel_after_ms: Some(20_000),
            history_builds: 0,
            restart_after_ms: None,
        },
        expected_slowest_health_ms_at_most: 1_000,
        expected_settled_ms_at_most: 30_000,
    }];
    let gate = std::env::var(GATE_VARIABLE).unwrap_or_default();
    for test_case in test_cases {
        let true = test_case.gate == gate else {
            continue;
        };
        let observed = measured_in_own_process(
            concat!(
                module_path!(),
                "::given_a_production_sized_group_running_under_load_when_a_person_cancels_it_then_it_stops_promptly_and_nothing_is_left_open"
            ),
            test_case.scenario,
        )
        .expect("SQLBUILD_TEST_LOAD_GATE needs SQLBUILD_TEST_CONTROL_POSTGRES_URL");
        eprintln!("{}: {observed:?}", test_case.description);
        assert!(
            observed.running_at_cancel > 0 && observed.queued_at_cancel > 0,
            "{}: the cancel lands while members run and others wait: {observed:?}",
            test_case.description
        );
        assert_eq!(
            (
                observed.group_status.as_str(),
                observed.left_open,
                observed.nodes_unfinished,
            ),
            ("cancelled", 0, 0),
            "{}: the group ends cancelled with no run or node left open: {observed:?}",
            test_case.description
        );
        assert!(
            observed.members_cancelled >= observed.queued_at_cancel
                && observed.members_stopped_running > 0
                && observed.members_cancelled + observed.members_succeeded
                    == test_case.scenario.members as u64,
            "{}: every waiting member ends cancelled, at least one running member is stopped by its worker, and the rest succeeded: {observed:?}",
            test_case.description
        );
        assert_eq!(
            (
                observed.fences,
                observed.pool_timeouts,
                observed.control_database_failures,
                observed.unresponsive,
                observed.failures.len(),
            ),
            (0, 0, 0, 0, 0),
            "{}: no fence, pool timeout, control database failure, late heartbeat or worker failure: {observed:?}",
            test_case.description
        );
        assert!(
            observed.health_answers > 0
                && observed.slowest_health_ms <= test_case.expected_slowest_health_ms_at_most,
            "{}: /api/health answered {} times, the slowest in {} ms",
            test_case.description,
            observed.health_answers,
            observed.slowest_health_ms
        );
        assert!(
            observed.cancel_settled_ms <= test_case.expected_settled_ms_at_most,
            "{}: the group ended {} ms after the cancel",
            test_case.description,
            observed.cancel_settled_ms
        );
    }
}

#[test]
fn given_a_target_holding_heavy_recall_history_on_postgresql_when_its_location_lists_deliveries_then_it_answers_within_budget_without_scanning_a_recall_table()
 {
    let test_cases = [
        RecallHistoryGateTestCase {
            description: "500 runs, 1,000 rows in each invocation",
            gate: "pull_request",
            runs: 500,
            rows_per_invocation: 1_000,
            expected_listed: 2_000,
            expected_listing_ms_at_most: 1_000,
        },
        RecallHistoryGateTestCase {
            description: "2,000 runs, 1,000 rows in each invocation",
            gate: "nightly",
            runs: 2_000,
            rows_per_invocation: 1_000,
            expected_listed: 8_000,
            expected_listing_ms_at_most: 2_000,
        },
    ];
    let gate = std::env::var(GATE_VARIABLE).unwrap_or_default();
    for test_case in test_cases {
        let true = test_case.gate == gate else {
            continue;
        };
        run(async {
            let fixture = open_test_store(Backend::Postgres)
                .await
                .expect("SQLBUILD_TEST_LOAD_GATE needs SQLBUILD_TEST_CONTROL_POSTGRES_URL");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let publication = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let ended = seed_ended_runs(
                store,
                (location, publication.snapshot_id),
                (test_case.runs, test_case.rows_per_invocation),
            )
            .await;
            analyze_recall(store).await;
            let started = Instant::now();
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, page) = recall_deliveries_in::<SqlRunHost>(
                transaction,
                (location, "development"),
                &RecallDeliveryWindow {
                    since: ended - TimeDelta::minutes(1),
                    after: None,
                    limit: None,
                    run_log_days: None,
                },
            )
            .await
            .expect("list");
            let listed = page.invocations;
            let listing_ms = started.elapsed().as_millis();
            let (transaction, scanned) = sequential_recall_scans(transaction).await;
            commit(transaction).await.expect("commit");
            eprintln!(
                "{}: {} listed in {listing_ms} ms",
                test_case.description,
                listed.len()
            );
            assert_eq!(
                (
                    listed.len(),
                    listing_ms <= test_case.expected_listing_ms_at_most,
                    scanned,
                ),
                (test_case.expected_listed, true, Vec::<String>::new()),
                "{}: every invocation is listed within budget and no statement reads a Recall table whole; {listing_ms} ms",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
