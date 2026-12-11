//! A production-sized project on PostgreSQL across a network: the location's history sync, a large group start and the scheduler share the control store, and none starves the others.

use std::time::Duration;

use crate::api::tests::load_helpers::{group_runs_under_load, history_sync_during_group_start};
use crate::api::tests::test_types::{
    GroupRunsOutcome, GroupRunsUnderLoadTestCase, HistorySyncUnderLoadTestCase, LoadProject,
};
use crate::store::tests::store_helpers::run;

#[test]
fn given_a_large_group_starting_on_a_networked_store_when_the_location_syncs_its_history_then_every_page_is_taken_within_the_request_timeout()
 {
    let test_cases = [HistorySyncUnderLoadTestCase {
        description: "36,000 fingerprints in pages of 2,000 while a 66-member group of a 5,000-model project starts, 5 ms per statement",
        project: LoadProject {
            nodes: 5000,
            members: 66,
            member_nodes: 45,
            jobs: 40,
            job_nodes: 20,
            lanes: 6,
        },
        fingerprints: (36_000, 2000),
        latency: Duration::from_millis(5),
        expected_slowest_page_under: Duration::from_secs(30),
        expected_failed_pages: Vec::new(),
    }];
    for test_case in test_cases {
        let Some(observed) = run(history_sync_during_group_start(
            &test_case.project,
            test_case.fingerprints,
            test_case.latency,
        )) else {
            continue;
        };
        eprintln!("{}: {observed:?}", test_case.description);
        assert_eq!(
            (
                observed.failed_pages,
                observed.slowest_page < test_case.expected_slowest_page_under
            ),
            (test_case.expected_failed_pages, true),
            "{}: the slowest page took {:?} while the group started in {:?}",
            test_case.description,
            observed.slowest_page,
            observed.group_started_in
        );
    }
}

#[test]
fn given_two_large_group_runs_on_a_networked_store_when_workers_people_and_the_history_sync_share_it_then_nothing_starves_and_every_run_ends()
 {
    let test_cases = [GroupRunsUnderLoadTestCase {
        description: "a 66-member group and a 40-job group on 12 workers, with a 36,000-fingerprint sync, plans, a member retry and a group cancel, 5 ms per statement",
        project: LoadProject {
            nodes: 5000,
            members: 66,
            member_nodes: 45,
            jobs: 40,
            job_nodes: 20,
            lanes: 6,
        },
        workers: 12,
        fingerprints: (36_000, 2000),
        latency: Duration::from_millis(5),
        expected_answer_under: Duration::from_secs(1),
        expected_finalised_under: Duration::from_secs(5),
        expected_outcome: GroupRunsOutcome {
            member_group: ("success".into(), 2970),
            job_group: "cancelled".into(),
            active_runs: 0,
            most_unresponsive: 0,
            refused_answers: Vec::new(),
            failed_pages: Vec::new(),
            problems: (Vec::new(), Vec::new()),
        },
    }];
    for test_case in test_cases {
        let Some(observed) = run(group_runs_under_load(
            &test_case.project,
            (test_case.workers, test_case.fingerprints),
            test_case.latency,
        )) else {
            continue;
        };
        eprintln!("{}: {observed:?}", test_case.description);
        assert_eq!(
            (
                observed.outcome,
                observed.slowest_answers.0 < test_case.expected_answer_under,
                observed.slowest_answers.1 < test_case.expected_answer_under,
                observed.finalised_in < test_case.expected_finalised_under,
            ),
            (test_case.expected_outcome, true, true, true),
            "{}: health and the run list answered within {:?}, and the member group ended {:?} after its last member",
            test_case.description,
            observed.slowest_answers,
            observed.finalised_in
        );
    }
}
