use crate::full_compile::constants::FULL_COMPILE_REASONS;
use crate::full_compile::main::named_full_compile_reason::named_full_compile_reason;
use crate::full_compile::tests::test_types::NamedTestCase;

#[test]
fn given_reason_name_when_looked_up_then_finds_the_one_reason_it_names() {
    let test_cases = [
        NamedTestCase {
            description: "every listed name finds its own reason, so no two reasons share a name",
            names: FULL_COMPILE_REASONS
                .iter()
                .map(|reason| reason.name)
                .collect(),
            expected_reasons: FULL_COMPILE_REASONS.iter().copied().map(Some).collect(),
        },
        NamedTestCase {
            description: "a name no reason has finds none",
            names: vec!["no_such_reason"],
            expected_reasons: vec![None],
        },
    ];
    for test_case in test_cases {
        let found: Vec<_> = test_case
            .names
            .iter()
            .map(|name| named_full_compile_reason(name))
            .collect();
        assert_eq!(
            found, test_case.expected_reasons,
            "{}",
            test_case.description
        );
    }
}
