//! A production-sized project on PostgreSQL across a network: the location's history sync, a large group start and the scheduler share the control store, and none starves the others.

use std::time::Duration;

use crate::api::tests::load_helpers::history_sync_during_group_start;
use crate::api::tests::test_types::{HistorySyncUnderLoadTestCase, LoadProject};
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
