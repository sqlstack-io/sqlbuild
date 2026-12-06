use crate::redaction::main::bounded_warnings::bounded_warnings;
use crate::redaction::tests::helpers::numbered;
use crate::redaction::tests::test_types::BoundedWarningsTestCase;

#[test]
fn given_a_nodes_warnings_when_bounding_them_then_secrets_repeats_and_the_excess_are_dropped() {
    let test_cases = [
        BoundedWarningsTestCase {
            description: "a secret is redacted, and a repeat that differs only in it collapses",
            warnings: vec![
                "AUTOMATIC START CAPPED: password=orders-pass".into(),
                "no batches to process".into(),
                "AUTOMATIC START CAPPED: password=other-pass".into(),
            ],
            expected_warnings: vec![
                "AUTOMATIC START CAPPED: password=[REDACTED]".into(),
                "no batches to process".into(),
            ],
        },
        BoundedWarningsTestCase {
            description: "21 distinct warnings are all kept, since one line would only replace one",
            warnings: numbered(21),
            expected_warnings: numbered(21),
        },
        BoundedWarningsTestCase {
            description: "22 distinct warnings keep the first 20 and count the other 2",
            warnings: numbered(22),
            expected_warnings: numbered(20)
                .into_iter()
                .chain(["and 2 more warnings".to_owned()])
                .collect(),
        },
        BoundedWarningsTestCase {
            description: "repeats count once toward the bound",
            warnings: numbered(21).into_iter().chain(numbered(21)).collect(),
            expected_warnings: numbered(21),
        },
    ];
    for test_case in test_cases {
        let bounded = bounded_warnings(&test_case.warnings);
        assert_eq!(
            bounded, test_case.expected_warnings,
            "{}",
            test_case.description
        );
        assert_eq!(
            bounded_warnings(&bounded),
            bounded,
            "{}: bounding again changes nothing",
            test_case.description
        );
    }
}
