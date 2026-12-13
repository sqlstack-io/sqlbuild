//! A worker never inherits how its server reaches the control database, whether a URL or a file holding one.

use crate::workers::_helpers::invocation::excluded;
use crate::workers::tests::test_types::WorkerVariableTestCase;

#[test]
fn given_a_server_reading_its_control_url_from_a_variable_or_a_file_when_a_worker_starts_then_neither_reaches_it()
 {
    let test_cases = [
        WorkerVariableTestCase {
            description: "the configured variable",
            name: "ORDERS_CONTROL_URL",
            expected_excluded: true,
        },
        WorkerVariableTestCase {
            description: "the configured variable's file",
            name: "ORDERS_CONTROL_URL_FILE",
            expected_excluded: true,
        },
        WorkerVariableTestCase {
            description: "the default variable's file",
            name: "SQLBUILD_CONTROL_DATABASE_URL_FILE",
            expected_excluded: true,
        },
        WorkerVariableTestCase {
            description: "another file the project uses",
            name: "ORDERS_EXPORT_FILE",
            expected_excluded: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            excluded(test_case.name, "ORDERS_CONTROL_URL"),
            test_case.expected_excluded,
            "{}",
            test_case.description
        );
    }
}
