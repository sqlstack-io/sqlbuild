//! A production-sized job group run on PostgreSQL behind network latency, with simulated workers reporting and `/api/health` and a person's run list each answering within a second, ends cleanly without pool exhaustion, a fence or a late heartbeat while its location restarts and reconciles its warehouse history, a member a person retries after it fails resumes without holding up the rest while the person's plans are answered promptly, and a person's cancel midway stops it promptly: waiting members are cancelled, running ones stop at their next heartbeat, and nothing is left open. It runs only where `SQLBUILD_TEST_LOAD_GATE` names its size: `pull_request` for the slice pull requests run, `nightly` for the production size.

use crate::runs::tests::load_gate_helpers::measured_in_own_process;
use crate::runs::tests::load_gate_test_types::LoadScenario;
use crate::runs::tests::test_types::{LoadCancelTestCase, LoadGateTestCase, LoadRetryTestCase};

/// Selects which size of the scenario runs; unset, none does.
const GATE_VARIABLE: &str = "SQLBUILD_TEST_LOAD_GATE";

#[test]
fn given_a_production_sized_group_on_postgresql_behind_latency_when_simulated_workers_run_it_then_it_ends_cleanly_without_pool_exhaustion_fences_or_late_heartbeats()
 {
    let test_cases = [
        LoadGateTestCase {
            description: "20 members on 1,000 nodes, 8 workers, 2.5 ms each way",
            gate: "pull_request",
            scenario: LoadScenario {
                nodes: 1_000,
                members: 20,
                layer_width: 5,
                workers: 8,
                node_work_ms: 20,
                latency_us: 2_500,
                cancel_after_ms: None,
                history_builds: 7,
                restart_after_ms: Some(30_000),
                failed_member: None,
                plans: 0,
            },
            expected_slowest_answer_ms_at_most: 1_000,
            expected_finalised_ms_at_most: 10_000,
            expected_history: (7_000, 200, 200, 7_000),
        },
        LoadGateTestCase {
            description: "66 members on 5,016 nodes, 16 workers, 2.5 ms each way",
            gate: "nightly",
            scenario: LoadScenario {
                nodes: 5_016,
                members: 66,
                layer_width: 11,
                workers: 16,
                node_work_ms: 20,
                latency_us: 2_500,
                cancel_after_ms: None,
                history_builds: 7,
                restart_after_ms: Some(30_000),
                failed_member: None,
                plans: 0,
            },
            expected_slowest_answer_ms_at_most: 1_000,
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
                && observed.slowest_health_ms <= test_case.expected_slowest_answer_ms_at_most,
            "{}: /api/health answered {} times, the slowest in {} ms",
            test_case.description,
            observed.health_answers,
            observed.slowest_health_ms
        );
        assert!(
            observed.run_list_answers > 0
                && observed.run_list_failures == 0
                && observed.slowest_run_list_ms <= test_case.expected_slowest_answer_ms_at_most,
            "{}: a person's run list answered {} times and failed {} times, the slowest in {} ms",
            test_case.description,
            observed.run_list_answers,
            observed.run_list_failures,
            observed.slowest_run_list_ms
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
            workers: 8,
            node_work_ms: 20,
            latency_us: 2_500,
            cancel_after_ms: Some(20_000),
            history_builds: 0,
            restart_after_ms: None,
            failed_member: None,
            plans: 0,
        },
        expected_slowest_answer_ms_at_most: 1_000,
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
                && observed.slowest_health_ms <= test_case.expected_slowest_answer_ms_at_most,
            "{}: /api/health answered {} times, the slowest in {} ms",
            test_case.description,
            observed.health_answers,
            observed.slowest_health_ms
        );
        assert!(
            observed.run_list_answers > 0
                && observed.run_list_failures == 0
                && observed.slowest_run_list_ms <= test_case.expected_slowest_answer_ms_at_most,
            "{}: a person's run list answered {} times and failed {} times, the slowest in {} ms",
            test_case.description,
            observed.run_list_answers,
            observed.run_list_failures,
            observed.slowest_run_list_ms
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
fn given_a_production_sized_group_running_under_load_when_a_failed_member_is_retried_then_the_rest_keep_going_and_the_group_succeeds()
 {
    let test_cases = [LoadRetryTestCase {
        description: "the pull-request slice with a first-layer member failing halfway, retried by a person",
        gate: "pull_request",
        scenario: LoadScenario {
            nodes: 1_000,
            members: 20,
            layer_width: 5,
            workers: 8,
            node_work_ms: 20,
            latency_us: 2_500,
            cancel_after_ms: None,
            history_builds: 0,
            restart_after_ms: None,
            failed_member: Some(0),
            plans: 5,
        },
        expected_slowest_answer_ms_at_most: 1_000,
        expected_finalised_ms_at_most: 10_000,
        expected_slowest_plan_ms_at_most: 15_000,
        expected_retry_answer_ms_at_most: 5_000,
    }];
    let gate = std::env::var(GATE_VARIABLE).unwrap_or_default();
    for test_case in test_cases {
        let true = test_case.gate == gate else {
            continue;
        };
        let observed = measured_in_own_process(
            concat!(
                module_path!(),
                "::given_a_production_sized_group_running_under_load_when_a_failed_member_is_retried_then_the_rest_keep_going_and_the_group_succeeds"
            ),
            test_case.scenario,
        )
        .expect("SQLBUILD_TEST_LOAD_GATE needs SQLBUILD_TEST_CONTROL_POSTGRES_URL");
        eprintln!("{}: {observed:?}", test_case.description);
        let members = test_case.scenario.members as u64;
        let nodes = (test_case.scenario.nodes / test_case.scenario.members) as u64 * members;
        assert_eq!(
            (
                observed.retried,
                observed.group_status.as_str(),
                observed.members_failed,
                observed.members_succeeded,
                observed.nodes_succeeded,
                observed.left_open,
                observed.nodes_unfinished,
            ),
            (true, "success", 1, members, nodes, 0, 0),
            "{}: the failed attempt stays failed, its retry and every other member succeed, every node is built once, and nothing is left open: {observed:?}",
            test_case.description
        );
        let plans = observed
            .plans
            .expect("the person's plans were all answered");
        assert!(
            (plans.answered, plans.served)
                == (
                    test_case.scenario.plans as u64,
                    test_case.scenario.plans as u64
                )
                && plans.slowest_ms <= test_case.expected_slowest_plan_ms_at_most,
            "{}: the location answered each of the person's plans once, the slowest in {} ms: {observed:?}",
            test_case.description,
            plans.slowest_ms
        );
        let (retry_status, retry_ms) = observed
            .retry_answer
            .expect("the person's retry request was answered");
        assert!(
            retry_status == 200 && retry_ms <= test_case.expected_retry_answer_ms_at_most,
            "{}: the server accepted the person's retry within {} ms, answering {retry_status} in {retry_ms} ms: {observed:?}",
            test_case.description,
            test_case.expected_retry_answer_ms_at_most
        );
        assert!(
            observed.other_nodes_started_during_retry > 0,
            "{}: other members kept starting nodes between the retry request and its end: {observed:?}",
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
                && observed.slowest_health_ms <= test_case.expected_slowest_answer_ms_at_most,
            "{}: /api/health answered {} times, the slowest in {} ms",
            test_case.description,
            observed.health_answers,
            observed.slowest_health_ms
        );
        assert!(
            observed.run_list_answers > 0
                && observed.run_list_failures == 0
                && observed.slowest_run_list_ms <= test_case.expected_slowest_answer_ms_at_most,
            "{}: a person's run list answered {} times and failed {} times, the slowest in {} ms",
            test_case.description,
            observed.run_list_answers,
            observed.run_list_failures,
            observed.slowest_run_list_ms
        );
        assert!(
            observed.finalised_ms <= test_case.expected_finalised_ms_at_most,
            "{}: the group ended {} ms after its last member",
            test_case.description,
            observed.finalised_ms
        );
    }
}
