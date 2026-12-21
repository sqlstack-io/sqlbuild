//! The standalone API and the store must agree after a restart.

use std::process::Command;

use crate::test_types::PublicationTestCase;

#[test]
fn given_a_changed_job_when_restarting_dev_then_the_api_reads_the_new_snapshot() {
    let test_cases = [PublicationTestCase {
        description: "a rejected schedule between valid publications leaves no partial snapshot",
        expected_jobs: ["daily_orders", "morning_orders"],
    }];
    for test_case in test_cases {
        let output = Command::new("python")
            .args([
                "-I",
                "-S",
                "-B",
                "tests/smoke/publication.py",
                env!("CARGO_BIN_EXE_fixture-host"),
            ])
            .output()
            .expect("exercise the fixture API");
        assert!(
            output.status.success(),
            "{}: {}",
            test_case.description,
            String::from_utf8_lossy(&output.stderr)
        );
        let jobs: Vec<String> =
            serde_json::from_slice(&output.stdout).expect("read published jobs");
        assert_eq!(jobs, test_case.expected_jobs, "{}", test_case.description);
    }
}
