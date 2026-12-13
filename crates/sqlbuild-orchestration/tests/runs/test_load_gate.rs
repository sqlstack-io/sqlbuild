//! A production-sized job group run on PostgreSQL behind network latency, with simulated workers reporting and `/api/health` polled, ends cleanly without pool exhaustion, a fence or a late heartbeat. It runs only where `SQLBUILD_TEST_LOAD_GATE` names its size: `pull_request` for the slice pull requests run, `nightly` for the production size.

use crate::runs::tests::load_gate_helpers::measured_in_own_process;
use crate::runs::tests::load_gate_test_types::LoadScenario;
use crate::runs::tests::test_types::LoadGateTestCase;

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
            },
            expected_slowest_health_ms_at_most: 1_000,
            expected_finalised_ms_at_most: 10_000,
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
            },
            expected_slowest_health_ms_at_most: 1_000,
            expected_finalised_ms_at_most: 10_000,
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
    }
}
