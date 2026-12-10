//! A fingerprint page retried after a busy server cut it off partway mirrors the same rows as one clean delivery, with none lost or doubled.

use crate::store::tests::store_helpers::run;
use crate::store::tests::store_test_types::Backend;
use crate::warehouse_metadata::tests::helpers::redelivered_fingerprints;
use crate::warehouse_metadata::tests::test_types::RedeliveredPageTestCase;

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
