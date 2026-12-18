//! A large republish under request load keeps `/livez` answering, decodes and serializes the new snapshot once however many people read it, and leaves no transaction idle: a sampler on its own thread may see no session idle between the same two statements for more than 20 of its 50 ms samples, the 1 s limit counted in the sampler's own turns, so a paused process or database server, which pauses the sampler too, can't fail it.

use crate::api::tests::republish_load_helpers::measured_in_own_process;
use crate::api::tests::test_types::RepublishLoadTestCase;

#[cfg(target_os = "linux")]
#[test]
fn given_a_large_project_when_it_republishes_under_request_load_then_livez_answers_and_snapshot_copies_and_transactions_stay_bounded()
 {
    let test_cases = [RepublishLoadTestCase {
        description: "2,300 models republished while people watch and read their node states",
        nodes: 2300,
        expected_copies: [1, 1, 1],
        expected_slowest_livez_ms_at_most: 1000,
        expected_idle_samples_at_most: 20,
    }];
    for test_case in test_cases {
        let Some(observed) = measured_in_own_process(
            concat!(
                module_path!(),
                "::given_a_large_project_when_it_republishes_under_request_load_then_livez_answers_and_snapshot_copies_and_transactions_stay_bounded"
            ),
            test_case.nodes,
        ) else {
            continue;
        };
        eprintln!("{}: {observed:?}", test_case.description);
        assert!(
            observed.caught_up && observed.livez_answers > 0,
            "{}: node states caught up {}, /livez answered {} times",
            test_case.description,
            observed.caught_up,
            observed.livez_answers
        );
        assert!(
            observed.slowest_livez_ms <= test_case.expected_slowest_livez_ms_at_most,
            "{}: /livez took {} ms",
            test_case.description,
            observed.slowest_livez_ms
        );
        assert!(
            [
                observed.decoded_snapshots,
                observed.built_catalogs,
                observed.states_bodies,
            ] == test_case.expected_copies,
            "{}: the republish decoded {} whole snapshots, built {} catalogs and serialized {} node-state bodies",
            test_case.description,
            observed.decoded_snapshots,
            observed.built_catalogs,
            observed.states_bodies
        );
        assert!(
            observed.idle_samples <= test_case.expected_idle_samples_at_most,
            "{}: {} samples 50 ms apart saw one session idle in a transaction, for {} ms",
            test_case.description,
            observed.idle_samples,
            observed.longest_idle_in_transaction_ms
        );
    }
}
