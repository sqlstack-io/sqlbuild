use crate::init_command::main::init_project_name::init_project_name;
use crate::init_command::tests::test_types::NameTestCase;
#[test]
fn given_directory_name_when_naming_project_then_normalizes_separators_and_case() {
    let test_cases = [
        NameTestCase {
            description: "dashes and spaces become underscores",
            directory_name: "Demo-Project Name",
            expected_name: "demo_project_name",
        },
        NameTestCase {
            description: "non-ASCII letters lowercase",
            directory_name: "UPPER_Ünïcode",
            expected_name: "upper_ünïcode",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            init_project_name(test_case.directory_name),
            test_case.expected_name,
            "{}",
            test_case.description
        );
    }
}
