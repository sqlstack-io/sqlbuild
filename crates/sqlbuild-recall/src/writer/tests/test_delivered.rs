//! Asking a store which listed invocations it holds probes its unique key, so a delivery pass's anti-join stays fast on a large store.

use crate::writer::tests::helpers::delivered_lookup;
use crate::writer::tests::test_types::DeliveredLookupTestCase;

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
