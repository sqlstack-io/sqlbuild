use crate::terminal::_helpers::stream::{line_reset, lost_stdout};
use crate::terminal::models::LostStdout;
use crate::terminal::tests::test_types::{LineResetTestCase, LostStdoutTestCase};
use std::io;
/// Thresholds recorded from CPython 3.12 writing to a pipe without a reader.
#[test]
fn given_lost_stdout_bytes_when_classifying_then_python_buffer_outcome_matches() {
    let test_cases = [
        LostStdoutTestCase {
            description: "half the buffer stays until the final flush",
            total: 4096,
            expected_lost: LostStdout::AtExit("BrokenPipeError: [Errno 32] Broken pipe".to_owned()),
        },
        LostStdoutTestCase {
            description: "more than half is dropped by the failed flush",
            total: 4097,
            expected_lost: LostStdout::Dropped,
        },
        LostStdoutTestCase {
            description: "a full buffer fails the write",
            total: 8192,
            expected_lost: LostStdout::Raised("BrokenPipeError: [Errno 32] Broken pipe".to_owned()),
        },
    ];

    for test_case in test_cases {
        let error: io::Error = io::Error::from(io::ErrorKind::BrokenPipe);

        assert_eq!(
            lost_stdout(test_case.total, &error),
            test_case.expected_lost,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_child_spinner_on_the_terminal_when_writing_then_its_line_is_erased_first() {
    let test_cases = [
        LineResetTestCase {
            description: "a terminal shared with a location interpreter",
            shared: true,
            terminal: true,
            expected_reset: b"\r\x1b[K",
        },
        LineResetTestCase {
            description: "a log file shared with the interpreter keeps its bytes",
            shared: true,
            terminal: false,
            expected_reset: b"",
        },
        LineResetTestCase {
            description: "a terminal no child draws on",
            shared: false,
            terminal: true,
            expected_reset: b"",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            line_reset(test_case.shared, test_case.terminal),
            test_case.expected_reset,
            "{}",
            test_case.description
        );
    }
}
