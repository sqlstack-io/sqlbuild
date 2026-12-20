//! A fingerprint page retried after a busy server cut it off mirrors the same rows as one clean delivery, with none lost or doubled, and a page is never left half applied.

use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::warehouse_metadata::tests::helpers::{
    interrupted_fingerprints, redelivered_fingerprints,
};
use crate::warehouse_metadata::tests::test_types::{
    InterruptedPageTestCase, RedeliveredPageTestCase,
};

#[test]
fn given_a_page_cut_off_after_some_chunks_when_it_is_sent_again_then_the_mirror_matches_one_clean_delivery()
 {
    let ids = |count: usize| -> Vec<String> {
        (0..count)
            .map(|index| format!("orders-build-{index:04}"))
            .collect()
    };
    let test_cases = [
        RedeliveredPageTestCase {
            description: "SQLite: one chunk of nine committed before the retry",
            backend: Backend::Sqlite,
            delivery: (450, Some(50)),
            expected_outcome: (ids(450), true, true),
        },
        RedeliveredPageTestCase {
            description: "PostgreSQL: one chunk of nine committed before the retry",
            backend: Backend::Postgres,
            delivery: (450, Some(50)),
            expected_outcome: (ids(450), true, true),
        },
        RedeliveredPageTestCase {
            description: "PostgreSQL: eight chunks of nine committed before the retry",
            backend: Backend::Postgres,
            delivery: (450, Some(400)),
            expected_outcome: (ids(450), true, true),
        },
        RedeliveredPageTestCase {
            description: "PostgreSQL: the whole page committed before the retry applies nothing",
            backend: Backend::Postgres,
            delivery: (450, Some(450)),
            expected_outcome: (ids(450), false, true),
        },
    ];
    for test_case in test_cases {
        let Some(outcome) = run(redelivered_fingerprints(
            test_case.backend,
            test_case.delivery,
        )) else {
            continue;
        };
        assert_eq!(
            outcome, test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_delivery_cut_off_after_its_writer_turn_when_the_page_is_sent_again_then_it_left_the_whole_page_and_the_retry_rewrites_nothing()
 {
    let test_cases = [
        InterruptedPageTestCase {
            description: "SQLite: 1,000 fingerprints",
            backend: Backend::Sqlite,
            records: 1000,
            expected_outcome: (1000, false, true),
        },
        InterruptedPageTestCase {
            description: "PostgreSQL: 1,000 fingerprints",
            backend: Backend::Postgres,
            records: 1000,
            expected_outcome: (1000, false, true),
        },
    ];
    for test_case in test_cases {
        let Some(outcome) = run(interrupted_fingerprints(
            test_case.backend,
            test_case.records,
        )) else {
            continue;
        };
        assert_eq!(
            outcome, test_case.expected_outcome,
            "{}: a page commits in the one writer turn it takes, so a delivery stopped after that turn left all of it and its retry finds nothing to write",
            test_case.description
        );
    }
}
