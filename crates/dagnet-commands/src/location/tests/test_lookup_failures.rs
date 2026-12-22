use crate::location::models::GenerationLookups;
use crate::location::tests::helpers::{answered, failed};
use crate::location::tests::test_types::LookupFailuresTestCase;
#[test]
fn given_failed_generation_lookups_when_counted_then_the_third_in_a_row_is_reported_once() {
    let test_cases = [
        LookupFailuresTestCase {
            description: "two failures report nothing",
            lookups: &[failed, failed],
            expected_reports: &[false, false],
        },
        LookupFailuresTestCase {
            description: "the third failure in a row reports, later ones in the streak don't",
            lookups: &[failed, failed, failed, failed, failed],
            expected_reports: &[false, false, true, false, false],
        },
        LookupFailuresTestCase {
            description: "an answered lookup ends the streak",
            lookups: &[failed, failed, answered, failed, failed, failed],
            expected_reports: &[false, false, false, false, false, true],
        },
    ];
    for test_case in test_cases {
        let mut lookups = GenerationLookups::default();
        let reports: Vec<bool> = test_case
            .lookups
            .iter()
            .map(|lookup| lookup(&mut lookups))
            .collect();
        assert_eq!(
            reports, test_case.expected_reports,
            "{}",
            test_case.description
        );
    }
}
