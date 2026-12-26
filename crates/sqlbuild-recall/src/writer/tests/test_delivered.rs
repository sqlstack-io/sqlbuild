//! A store holds an invocation once it has its header and a delivery row, and asking which listed invocations it holds probes its unique keys, so a delivery pass's anti-join stays fast on a large store.

use std::collections::BTreeSet;

use crate::writer::tests::helpers::{delivered_among, delivered_lookup};
use crate::writer::tests::test_types::{DeliveredLookupTestCase, DeliveredPartsTestCase};

#[test]
fn given_a_store_holding_parts_of_invocations_when_asked_which_it_holds_then_only_those_with_a_header_and_a_delivery_row_count()
 {
    let test_cases = [
        DeliveredPartsTestCase {
            description: "a copy an earlier release left after its delivery rows and before its header is copied again",
            headers: &[0],
            deliveries: &[0, 1],
            expected_delivered: &["worker/claim-000000/session"],
        },
        DeliveredPartsTestCase {
            description: "a live copy stopped after its header and before its delivery rows is copied again",
            headers: &[0, 1],
            deliveries: &[1],
            expected_delivered: &["worker/claim-000001/session"],
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            delivered_among(test_case.headers, test_case.deliveries, 3),
            test_case
                .expected_delivered
                .iter()
                .map(|id| (*id).to_owned())
                .collect::<BTreeSet<String>>(),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_large_store_when_asked_which_listed_invocations_it_holds_then_it_answers_within_its_bound()
 {
    let test_cases = [DeliveredLookupTestCase {
        description: "a server's full window of listed invocations against a store with far more",
        stored: 50_000,
        asked: 5_000,
        expected_held: 5_000,
        expected_instructions_at_most: 100_000,
    }];
    for test_case in test_cases {
        let (instructions, held) = delivered_lookup(test_case.stored, test_case.asked);
        assert_eq!(held, test_case.expected_held, "{}", test_case.description);
        assert!(
            instructions <= test_case.expected_instructions_at_most,
            "{}: took {instructions} SQLite VM instructions",
            test_case.description
        );
    }
}
