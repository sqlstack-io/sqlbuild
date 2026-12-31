use crate::configuration::errors::RulesConfigLoadError;
use crate::configuration::main::load_rules_config::load_rules_config;
use crate::configuration::tests::helpers::project_with;
use crate::configuration::tests::test_types::{RulesConfigFailureTestCase, RulesConfigTestCase};

const SPLIT: &str = "name = \"shop\"\nconfig_dir = \"config\"\n";
const EXCEPTION_A: &str = "[[rules.rule_exceptions]]\nrule = \"SQBRTEST202\"\npath = \"sql/models/a.sql\"\nreason = \"A\"\n";
const EXCEPTION_B: &str = "[[rules.rule_exceptions]]\nrule = \"SQBRTEST202\"\npath = \"sql/models/b.sql\"\nreason = \"B\"\n";

#[test]
fn given_rules_in_the_project_file_or_its_folder_when_loading_then_exceptions_join_in_path_order() {
    let test_cases = [
        RulesConfigTestCase {
            description: "rules in the project file",
            files: &[(
                "sqlbuild_project.toml",
                "name = \"shop\"\n\n[[rules.rule_exceptions]]\nrule = \"SQBRTEST202\"\n\
                 path = \"sql/models/a.sql\"\nreason = \"A\"\n",
            )],
            expected_exception_rules: &["A"],
        },
        RulesConfigTestCase {
            description: "rules split over a folder",
            files: &[
                ("sqlbuild_project.toml", SPLIT),
                ("config/rules/exceptions/b.toml", EXCEPTION_B),
                ("config/rules/exceptions/a.toml", EXCEPTION_A),
            ],
            expected_exception_rules: &["A", "B"],
        },
    ];

    for test_case in test_cases {
        let directory = project_with(test_case.files);

        let config = load_rules_config(directory.path()).expect(test_case.description);

        let reasons: Vec<&str> = config
            .rule_exceptions
            .iter()
            .map(|exception| exception.reason.as_str())
            .collect();
        assert_eq!(
            reasons, test_case.expected_exception_rules,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_an_invalid_rule_setting_in_the_folder_when_loading_then_the_error_names_its_file_and_line()
{
    let test_cases = [
        RulesConfigFailureTestCase {
            description: "an exception without a reason",
            files: &[
                ("sqlbuild_project.toml", SPLIT),
                ("config/rules/exceptions/a.toml", EXCEPTION_A),
                (
                    "config/rules/exceptions/b.toml",
                    "\n[[rules.rule_exceptions]]\nrule = \"SQBRTEST202\"\npath = \"sql/models/b.sql\"\n",
                ),
            ],
            expected_message: "config/rules/exceptions/b.toml:2: rules.rule_exceptions.reason \
                               must be a non-empty value",
        },
        RulesConfigFailureTestCase {
            description: "an empty layout",
            files: &[
                ("sqlbuild_project.toml", SPLIT),
                (
                    "config/rules.toml",
                    "[rules]\n\n[rules.layout]\nlevels = []\n",
                ),
            ],
            expected_message: "config/rules.toml:3: rules.layout.levels must contain at least \
                               one normalized relative path",
        },
    ];

    for test_case in test_cases {
        let directory = project_with(test_case.files);

        let error = load_rules_config(directory.path()).expect_err(test_case.description);

        assert_eq!(
            error,
            RulesConfigLoadError::Invalid(test_case.expected_message.to_owned()),
            "{}",
            test_case.description
        );
    }
}
