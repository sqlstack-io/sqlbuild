//! A run read names the variables a run set and withholds their values, however `--vars` was typed.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::runs::_helpers::lifecycle::withheld_vars::{withheld_command, withheld_settings};
use crate::runs::tests::test_types::WithheldVarsTestCase;

#[test]
fn given_a_run_with_variables_when_a_person_reads_it_then_only_their_names_show() {
    let test_cases: [WithheldVarsTestCase; 8] = [
        WithheldVarsTestCase {
            description: "a JSON object keeps its names in order",
            command: &[
                "build",
                "--select",
                "orders",
                "--vars",
                r#"{"region":"eu","day":7}"#,
            ],
            settings: json!({"vars": {"region": "eu", "day": 7}, "full_refresh": true}),
            expected_command: &[
                "build",
                "--select",
                "orders",
                "--vars",
                r#"{"region":"[REDACTED]","day":"[REDACTED]"}"#,
            ],
            expected_settings: json!({"vars": {"region": "[REDACTED]", "day": "[REDACTED]"}, "full_refresh": true}),
        },
        WithheldVarsTestCase {
            description: "repeated KEY=VALUE values keep each key",
            command: &["build", "--vars", "region=eu", "--vars", "token=a=b"],
            settings: json!({"vars": {"region": "eu", "token": "a=b"}}),
            expected_command: &[
                "build",
                "--vars",
                "region=[REDACTED]",
                "--vars",
                "token=[REDACTED]",
            ],
            expected_settings: json!({"vars": {"region": "[REDACTED]", "token": "[REDACTED]"}}),
        },
        WithheldVarsTestCase {
            description: "an attached value and an abbreviation",
            command: &[
                "build",
                r#"--vars={"region":"eu"}"#,
                "--var",
                "day=7",
                "--va=x=1",
            ],
            settings: json!({}),
            expected_command: &[
                "build",
                r#"--vars={"region":"[REDACTED]"}"#,
                "--var",
                "day=[REDACTED]",
                "--va=x=[REDACTED]",
            ],
            expected_settings: json!({}),
        },
        WithheldVarsTestCase {
            description: "an unparseable value shows nothing of it",
            command: &["build", "--vars", "{region: eu}"],
            settings: json!({"vars": "{region: eu}"}),
            expected_command: &["build", "--vars", "[REDACTED]"],
            expected_settings: json!({"vars": "[REDACTED]"}),
        },
        WithheldVarsTestCase {
            description: "words after the terminator and other options stay as typed",
            command: &["build", "--select", "orders", "--", "--vars", "region=eu"],
            settings: json!({"full_refresh": true}),
            expected_command: &["build", "--select", "orders", "--", "--vars", "region=eu"],
            expected_settings: json!({"full_refresh": true}),
        },
        WithheldVarsTestCase {
            description: "--v is read as --vars, as the parser reads it where it is unique",
            command: &["seed", "--v", "region=eu", "--v=token=abc"],
            settings: json!({"vars": {"region": "eu", "token": "abc"}}),
            expected_command: &["seed", "--v", "region=[REDACTED]", "--v=token=[REDACTED]"],
            expected_settings: json!({"vars": {"region": "[REDACTED]", "token": "[REDACTED]"}}),
        },
        WithheldVarsTestCase {
            description: "a missing value consumes nothing and other --v options stay as typed",
            command: &["build", "--vars", "--full-refresh", "--verbose"],
            settings: json!({}),
            expected_command: &["build", "--vars", "--full-refresh", "--verbose"],
            expected_settings: json!({}),
        },
        WithheldVarsTestCase {
            description: "a job's own variables are withheld with the run's",
            command: &["build", "--select", "job:orders_job"],
            settings: json!({"vars": {"amount": "5"}, "concurrency": 2}),
            expected_command: &["build", "--select", "job:orders_job"],
            expected_settings: json!({"vars": {"amount": "[REDACTED]"}, "concurrency": 2}),
        },
    ];
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|word| (*word).to_owned())
            .collect();
        let settings: BTreeMap<String, Value> =
            serde_json::from_value(test_case.settings.clone()).expect("settings object");
        let shown: (Vec<String>, Value) = (
            withheld_command(command),
            serde_json::to_value(withheld_settings(settings)).expect("settings json"),
        );
        assert_eq!(
            shown,
            (
                test_case
                    .expected_command
                    .iter()
                    .map(|word| (*word).to_owned())
                    .collect(),
                test_case.expected_settings
            ),
            "{}",
            test_case.description
        );
    }
}
