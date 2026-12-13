//! Test scripts are written from a child process, so no test thread holds a write handle a parallel fork could inherit and make a script's launch fail with ETXTBSY.

use crate::native_commands::tests::helpers::{write_in_process, write_script, written_here};
use crate::native_commands::tests::test_types::ScriptWriterTestCase;

#[test]
fn given_a_test_script_when_written_then_this_thread_never_writes_it_and_the_script_runs() {
    let test_cases = [
        ScriptWriterTestCase {
            description: "write_script writes from a child process",
            writer: write_script,
            expected_written_here: false,
        },
        ScriptWriterTestCase {
            description: "writing in this process, the race write_script avoids",
            writer: write_in_process,
            expected_written_here: true,
        },
    ];
    let output = "x".repeat(16 * 1024);
    let body = format!("#!/bin/sh\nprintf '%s' '{output}'\n");
    for test_case in test_cases {
        let directory = tempfile::tempdir().expect("temporary directory");
        let script = directory.path().join("script");
        let before = written_here();
        (test_case.writer)(&script, &body);
        let written = written_here() - before;
        assert_eq!(
            written >= body.len(),
            test_case.expected_written_here,
            "{}: this thread wrote {written} bytes of a {}-byte script",
            test_case.description,
            body.len()
        );
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(&script).expect("metadata").permissions(),
        ) & 0o777;
        // `sh` only reads the script, so even the in-process control can't meet ETXTBSY here.
        let ran = std::process::Command::new("sh")
            .arg(&script)
            .output()
            .expect("run the script");
        assert_eq!(
            (mode, ran.status.success(), ran.stdout.len()),
            (0o755, true, output.len()),
            "{}: the script is executable, runs and prints its output",
            test_case.description
        );
    }
}
