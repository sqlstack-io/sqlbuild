//! A run read names the variables a run set to every reader, and shows their values, in its variables and its command, only to one with view.sql.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::runs::_helpers::lifecycle::withheld_vars::shown_command;
use crate::runs::tests::test_types::WithheldVarsTestCase;

#[test]
fn given_a_run_with_variables_when_a_person_reads_it_then_values_show_only_with_view_sql() {
    let test_cases: [WithheldVarsTestCase; 11] = [
        WithheldVarsTestCase {
            description: "a JSON object keeps its names in the command and lists them by name",
            values: false,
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
            expected_settings: json!({"full_refresh": true}),
            expected_variables: json!([{"name": "day"}, {"name": "region"}]),
        },
        WithheldVarsTestCase {
            description: "a reader with view.sql sees the command as typed and each value",
            values: true,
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
                r#"{"region":"eu","day":7}"#,
            ],
            expected_settings: json!({"full_refresh": true}),
            expected_variables: json!([{"name": "day", "value": 7}, {"name": "region", "value": "eu"}]),
        },
        WithheldVarsTestCase {
            description: "repeated KEY=VALUE values keep each key",
            values: false,
            command: &["build", "--vars", "region=eu", "--vars", "token=a=b"],
            settings: json!({"vars": {"region": "eu", "token": "a=b"}}),
            expected_command: &[
                "build",
                "--vars",
                "region=[REDACTED]",
                "--vars",
                "token=[REDACTED]",
            ],
            expected_settings: json!({}),
            expected_variables: json!([{"name": "region"}, {"name": "token"}]),
        },
        WithheldVarsTestCase {
            description: "an attached value and an abbreviation",
            values: false,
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
            expected_variables: json!([]),
        },
        WithheldVarsTestCase {
            description: "an unparseable value shows nothing of it",
            values: false,
            command: &["build", "--vars", "{region: eu}"],
            settings: json!({"vars": "{region: eu}"}),
            expected_command: &["build", "--vars", "[REDACTED]"],
            expected_settings: json!({}),
            expected_variables: json!([]),
        },
        WithheldVarsTestCase {
            description: "words after the terminator and other options stay as typed",
            values: false,
            command: &["build", "--select", "orders", "--", "--vars", "region=eu"],
            settings: json!({"full_refresh": true}),
            expected_command: &["build", "--select", "orders", "--", "--vars", "region=eu"],
            expected_settings: json!({"full_refresh": true}),
            expected_variables: json!([]),
        },
        WithheldVarsTestCase {
            description: "--v is read as --vars, as the parser reads it where it is unique",
            values: false,
            command: &["seed", "--v", "region=eu", "--v=token=abc"],
            settings: json!({"vars": {"region": "eu", "token": "abc"}}),
            expected_command: &["seed", "--v", "region=[REDACTED]", "--v=token=[REDACTED]"],
            expected_settings: json!({}),
            expected_variables: json!([{"name": "region"}, {"name": "token"}]),
        },
        WithheldVarsTestCase {
            description: "a missing value consumes nothing and other --v options stay as typed",
            values: false,
            command: &["build", "--vars", "--full-refresh", "--verbose"],
            settings: json!({}),
            expected_command: &["build", "--vars", "--full-refresh", "--verbose"],
            expected_settings: json!({}),
            expected_variables: json!([]),
        },
        WithheldVarsTestCase {
            description: "a job's own variables are named with the run's",
            values: false,
            command: &["build", "--select", "job:orders_job"],
            settings: json!({"vars": {"amount": "5"}, "concurrency": 2}),
            expected_command: &["build", "--select", "job:orders_job"],
            expected_settings: json!({"concurrency": 2}),
            expected_variables: json!([{"name": "amount"}]),
        },
        WithheldVarsTestCase {
            description: "variables a job declares as JSON text are named too",
            values: false,
            command: &["build", "--select", "job:orders_job"],
            settings: json!({"vars": r#"{"api_key": "orders-key-123"}"#}),
            expected_command: &["build", "--select", "job:orders_job"],
            expected_settings: json!({}),
            expected_variables: json!([{"name": "api_key"}]),
        },
        WithheldVarsTestCase {
            description: "a value that is itself null still shows to a reader with view.sql",
            values: true,
            command: &["build", "--vars", r#"{"cutoff":null}"#],
            settings: json!({"vars": {"cutoff": null}}),
            expected_command: &["build", "--vars", r#"{"cutoff":null}"#],
            expected_settings: json!({}),
            expected_variables: json!([{"name": "cutoff", "value": null}]),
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
        let (command, settings, variables) =
            shown_command(Some(command), settings, test_case.values);
        let shown: (Option<Vec<String>>, Value, Value) = (
            command,
            serde_json::to_value(settings).expect("settings json"),
            serde_json::to_value(variables).expect("variables json"),
        );
        assert_eq!(
            shown,
            (
                Some(
                    test_case
                        .expected_command
                        .iter()
                        .map(|word| (*word).to_owned())
                        .collect()
                ),
                test_case.expected_settings,
                test_case.expected_variables
            ),
            "{}",
            test_case.description
        );
    }
}
