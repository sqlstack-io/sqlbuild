//! Drive the executable with only a Python project in the working directory.

use serde_json::{Value, json};

use crate::helpers::run;
use crate::test_types::{BuildTestCase, FailureTestCase};

const PROJECT: &str = include_str!("project.py");

#[test]
fn given_a_python_project_when_running_dgn_then_plan_and_build_use_the_same_edges() {
    let test_cases = [
        BuildTestCase {
            description: "plan does not import the project and orders the check after its asset",
            command: "plan",
            project: format!("raise RuntimeError\n{PROJECT}"),
            expected_output: json!({
                "order": ["orders", "balanced"],
                "downstream": [["orders", ["balanced"]], ["balanced", []]],
                "upstream": [["orders", []], ["balanced", ["orders"]]],
                "kinds": {"orders": "asset", "balanced": "check"}
            }),
        },
        BuildTestCase {
            description: "the check receives the asset's sum",
            command: "build",
            project: format!(
                "from importlib.util import find_spec\nassert find_spec('sqlbuild') is None\n{PROJECT}"
            ),
            expected_output: json!({"orders": 10, "balanced": true}),
        },
    ];
    for test_case in test_cases {
        let output = run(test_case.command, &test_case.project);
        assert!(
            output.status.success(),
            "{}: {}",
            test_case.description,
            String::from_utf8_lossy(&output.stderr)
        );
        let actual: Value = serde_json::from_slice(&output.stdout).expect("read JSON");
        assert_eq!(
            actual, test_case.expected_output,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_bad_project_when_building_then_dgn_reports_the_failed_step() {
    let test_cases = [
        FailureTestCase {
            description: "the provider changes and the check fails",
            project: PROJECT.replace("3, 7", "3, 8"),
            expected_error: "check failed: balanced",
        },
        FailureTestCase {
            description: "unknown dependency fails before Python runs",
            project: PROJECT.replace("[orders]", "[missing]"),
            expected_error: "unknown dependency: missing",
        },
    ];
    for test_case in test_cases {
        let output = run("build", &test_case.project);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{}", test_case.description);
        assert!(
            stderr.contains(test_case.expected_error),
            "{}: {stderr}",
            test_case.description
        );
    }
}
