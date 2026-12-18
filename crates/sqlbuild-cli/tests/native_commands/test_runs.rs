//! `sqb runs` and `sqb logs` read as an API key, else without credentials, print what the server answers, and say how to sign in when it refuses.

use serde_json::json;

use crate::runs_helpers::{RUN_ID, listing, output_page, read_runs};
use crate::test_types::RunsCliTestCase;

const KEY: &str = "sqbk_synthetic_orders_reader_key_000000000";

#[test]
fn given_a_control_server_when_reading_runs_and_logs_then_the_cli_sends_the_right_credentials_and_prints_the_answer()
 {
    let test_cases = [
        RunsCliTestCase {
            description: "a listing without a key or session sends no credentials",
            key: None,
            arguments: &["runs"],
            answers: || vec![(200, listing())],
            expected_exit: 0,
            expected_requests: (1, 0),
            expected_stdout: "orders_job",
            expected_stderr: "",
        },
        RunsCliTestCase {
            description: "a key is sent with the listing",
            key: Some(KEY),
            arguments: &["runs", "--json"],
            answers: || vec![(200, listing())],
            expected_exit: 0,
            expected_requests: (1, 1),
            expected_stdout: RUN_ID,
            expected_stderr: "",
        },
        RunsCliTestCase {
            description: "a status filter that keeps nothing prints that none match",
            key: None,
            arguments: &["runs", "--status", "success"],
            answers: || vec![(200, listing())],
            expected_exit: 0,
            expected_requests: (1, 0),
            expected_stdout: "No runs match.",
            expected_stderr: "",
        },
        RunsCliTestCase {
            description: "a server that reads runs only with credentials says how to sign in",
            key: None,
            arguments: &["runs"],
            answers: || vec![(401, json!({}))],
            expected_exit: 1,
            expected_requests: (1, 0),
            expected_stdout: "",
            expected_stderr: "set SQLBUILD_API_KEY or run sqb login",
        },
        RunsCliTestCase {
            description: "logs print only the last lines asked for",
            key: None,
            arguments: &["logs", RUN_ID, "--tail", "2"],
            answers: || vec![(200, output_page(&["line 1", "line 2", "line 3"]))],
            expected_exit: 0,
            expected_requests: (1, 0),
            expected_stdout: "line 2\nline 3\n",
            expected_stderr: "",
        },
        RunsCliTestCase {
            description: "logs refused for want of view.evidence exit one with the refusal",
            key: Some(KEY),
            arguments: &["logs", RUN_ID],
            answers: || vec![(403, json!({"error": "needs view.evidence"}))],
            expected_exit: 1,
            expected_requests: (1, 1),
            expected_stdout: "",
            expected_stderr: "refused: needs view.evidence",
        },
        RunsCliTestCase {
            description: "a run ID that isn't a full UUID is refused before any request",
            key: None,
            arguments: &["logs", "0193f3a4"],
            answers: Vec::new,
            expected_exit: 2,
            expected_requests: (0, 0),
            expected_stdout: "",
            expected_stderr: "not a full run ID",
        },
    ];
    for test_case in test_cases {
        let (output, requests) =
            read_runs(test_case.key, test_case.arguments, &(test_case.answers)());
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let keyed: usize = requests
            .iter()
            .filter(|head| {
                head.to_ascii_lowercase()
                    .contains(&format!("authorization: bearer {KEY}").to_ascii_lowercase())
            })
            .count();
        let credentialed: usize = requests
            .iter()
            .filter(|head| {
                let head = head.to_ascii_lowercase();
                head.contains("\nauthorization:") || head.contains("\ncookie:")
            })
            .count();
        assert_eq!(
            (
                output.status.code(),
                (requests.len(), keyed),
                credentialed,
                stdout.contains(test_case.expected_stdout) && !stdout.contains("line 1"),
                stderr.contains(test_case.expected_stderr),
                stdout.contains(KEY) || stderr.contains(KEY),
            ),
            (
                Some(test_case.expected_exit),
                test_case.expected_requests,
                test_case.expected_requests.1,
                true,
                true,
                false,
            ),
            "{}: stdout {stdout:?}, stderr {stderr:?}",
            test_case.description
        );
    }
}
