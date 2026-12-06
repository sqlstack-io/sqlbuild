use crate::node_failures::main::record_failure::record_failure;
use crate::node_failures::models::FailureParts;
use crate::node_failures::tests::helpers::{parts, raised};
use crate::node_failures::tests::test_types::RecordFailureTestCase;

#[test]
fn given_failure_parts_when_recording_then_reason_is_never_empty() {
    let test_cases = [
        RecordFailureTestCase {
            description: "a site reason alone is the reason",
            parts: parts(Some("Loader read failed"), None),
            expected_reason: Some("Loader read failed"),
            expected_error_type: None,
            expected_refusal: None,
        },
        RecordFailureTestCase {
            description: "an exception with a message is its message",
            parts: parts(None, raised("TimeoutError", "read timed out", None)),
            expected_reason: Some("read timed out"),
            expected_error_type: Some("TimeoutError"),
            expected_refusal: None,
        },
        RecordFailureTestCase {
            description: "a site reason and an exception are joined, the reason first",
            parts: parts(
                Some("Loader read failed"),
                raised("RuntimeError", "loader failed", None),
            ),
            expected_reason: Some("Loader read failed: loader failed"),
            expected_error_type: Some("RuntimeError"),
            expected_refusal: None,
        },
        RecordFailureTestCase {
            description: "an exception without a message names its class and where it was raised",
            parts: parts(
                None,
                raised(
                    "CancelledError",
                    "  ",
                    Some("File \"loader.py\", line 6, in raw_events"),
                ),
            ),
            expected_reason: Some(
                "CancelledError raised without a message (File \"loader.py\", line 6, in raw_events)",
            ),
            expected_error_type: Some("CancelledError"),
            expected_refusal: None,
        },
        RecordFailureTestCase {
            description: "an exception without a message or place still names its class",
            parts: parts(None, raised("KeyError", "", None)),
            expected_reason: Some("KeyError raised without a message"),
            expected_error_type: Some("KeyError"),
            expected_refusal: None,
        },
        RecordFailureTestCase {
            description: "a blank reason with a message-less exception keeps only the exception's text",
            parts: parts(Some(" "), raised("KeyError", "", None)),
            expected_reason: Some("KeyError raised without a message"),
            expected_error_type: Some("KeyError"),
            expected_refusal: None,
        },
        RecordFailureTestCase {
            description: "no reason and no exception is refused, naming the node and the code path",
            parts: parts(None, None),
            expected_reason: None,
            expected_error_type: None,
            expected_refusal: Some(
                "internal error: sqlbuild.executor.load.main._execute.execute_loader recorded raw_events as failed without a reason",
            ),
        },
        RecordFailureTestCase {
            description: "a whitespace reason without an exception is refused like a missing one",
            parts: parts(Some(" \n"), None),
            expected_reason: None,
            expected_error_type: None,
            expected_refusal: Some(
                "internal error: sqlbuild.executor.load.main._execute.execute_loader recorded raw_events as failed without a reason",
            ),
        },
        RecordFailureTestCase {
            description: "a reason without an error code is refused",
            parts: FailureParts {
                code: None,
                ..parts(Some("Loader read failed"), None)
            },
            expected_reason: None,
            expected_error_type: None,
            expected_refusal: Some(
                "internal error: sqlbuild.executor.load.main._execute.execute_loader recorded raw_events as failed without a code",
            ),
        },
        RecordFailureTestCase {
            description: "an exception with a blank error code is refused",
            parts: FailureParts {
                code: Some(" ".to_owned()),
                ..parts(None, raised("TimeoutError", "read timed out", None))
            },
            expected_reason: None,
            expected_error_type: None,
            expected_refusal: Some(
                "internal error: sqlbuild.executor.load.main._execute.execute_loader recorded raw_events as failed without a code",
            ),
        },
    ];

    for test_case in test_cases {
        let result = record_failure(test_case.parts);
        let reason: Option<String> = result.as_ref().ok().map(|record| record.reason.clone());
        let error_type: Option<String> = result
            .as_ref()
            .ok()
            .and_then(|record| record.error_type.clone());
        let refusal: Option<String> = result.as_ref().err().map(ToString::to_string);
        assert_eq!(
            reason.as_deref(),
            test_case.expected_reason,
            "{}",
            test_case.description
        );
        assert_eq!(
            error_type.as_deref(),
            test_case.expected_error_type,
            "{}",
            test_case.description
        );
        assert_eq!(
            refusal.as_deref(),
            test_case.expected_refusal,
            "{}",
            test_case.description
        );
    }
}
