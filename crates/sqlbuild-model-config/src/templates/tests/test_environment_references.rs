use crate::templates::main::environment_references::environment_references;
use crate::templates::tests::test_types::EnvironmentReferencesTestCase;

#[test]
fn given_template_strings_when_listing_environment_references_then_each_named_variable_appears_once()
 {
    let test_cases = [
        EnvironmentReferencesTestCase {
            description: "a whole-string environment template",
            text: "${ENV:SNOWFLAKE_WAREHOUSE}",
            expected_names: &["SNOWFLAKE_WAREHOUSE"],
        },
        EnvironmentReferencesTestCase {
            description: "literal text and project variables name none",
            text: "BUILD_WH_${size}",
            expected_names: &[],
        },
        EnvironmentReferencesTestCase {
            description: "coalesce arguments and nested quoted templates, in order, once each",
            text: "${coalesce(ENV:PRIMARY, 'WH_${ENV:SUFFIX}', ENV:PRIMARY)}_${ENV:REGION}",
            expected_names: &["PRIMARY", "SUFFIX", "REGION"],
        },
        EnvironmentReferencesTestCase {
            description: "an unparsable template names none",
            text: "${coalesce(ENV:A,,ENV:B)}",
            expected_names: &[],
        },
        EnvironmentReferencesTestCase {
            description: "a context key is not an environment variable",
            text: "${CTX:model.name}",
            expected_names: &[],
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            environment_references(test_case.text),
            test_case.expected_names,
            "{}",
            test_case.description
        );
    }
}
