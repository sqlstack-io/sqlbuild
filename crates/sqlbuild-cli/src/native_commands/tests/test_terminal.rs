use crate::launcher::constants::{PROGRAM_NAME, PROGRAM_VERSION};
use crate::native_commands::tests::helpers::parse;
use crate::native_commands::tests::test_types::ParseTestCase;
use dagnet_commands::argv::models::Stream;
#[test]
fn given_version_among_options_when_parsing_natively_then_the_lone_version_line_prints() {
    let test_cases = [
        ParseTestCase {
            description: "after --no-color",
            argv: &["--no-color", "--version"],
            expected_needs_python: false,
        },
        ParseTestCase {
            description: "the short option after --debug",
            argv: &["--debug", "-V"],
            expected_needs_python: false,
        },
    ];

    for test_case in test_cases {
        let (outcome, host) = parse(test_case.argv);

        assert_eq!(
            (outcome.writes, outcome.parsed, host.needs_python),
            (
                vec![(
                    Stream::Stdout,
                    format!("{PROGRAM_NAME} {PROGRAM_VERSION}\n")
                )],
                Err(0),
                test_case.expected_needs_python,
            ),
            "{}",
            test_case.description
        );
    }
}
