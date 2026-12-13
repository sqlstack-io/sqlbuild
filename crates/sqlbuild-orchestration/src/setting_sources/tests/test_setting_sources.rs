use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::setting_sources::main::setting_sources::setting_sources;
use crate::setting_sources::models::SettingSource;
use crate::setting_sources::tests::test_types::SettingSourcesTestCase;

#[test]
fn given_a_command_starting_from_a_past_run_when_its_settings_are_traced_then_each_names_its_value_and_the_runs() {
    let test_cases = [
        SettingSourcesTestCase {
            description: "a typed flag shows the run's value it replaced, and an untyped one the run's own",
            recorded: json!({"full_refresh": true, "warehouse": "WH_S"}),
            settings: json!({"full_refresh": true, "warehouse": "WH_L"}),
            expected_rows: vec![
                ("full_refresh", None, Some(json!(true)), Some(json!(true))),
                ("warehouse", None, Some(json!("WH_L")), Some(json!("WH_S"))),
            ],
        },
        SettingSourcesTestCase {
            description: "vars trace key by key, keeping the run's other keys",
            recorded: json!({"vars": {"day": 7, "note": "late run"}}),
            settings: json!({"vars": {"day": 30, "note": "late run"}}),
            expected_rows: vec![
                ("vars", Some("day"), Some(json!(30)), Some(json!(7))),
                ("vars", Some("note"), Some(json!("late run")), Some(json!("late run"))),
            ],
        },
        SettingSourcesTestCase {
            description: "a typed cursor replaces the run's other kind of cursor, which shows with no value",
            recorded: json!({"start_cursor_ts": "2026-12-01T00:00:00+00:00"}),
            settings: json!({"start_cursor_int": 5}),
            expected_rows: vec![
                ("start_cursor_int", None, Some(json!(5)), None),
                ("start_cursor_ts", None, None, Some(json!("2026-12-01T00:00:00+00:00"))),
            ],
        },
        SettingSourcesTestCase {
            description: "vars the run never had come from the command line alone",
            recorded: json!({"no_tests": true}),
            settings: json!({"no_tests": true, "vars": {"day": 30}}),
            expected_rows: vec![
                ("no_tests", None, Some(json!(true)), Some(json!(true))),
                ("vars", Some("day"), Some(json!(30)), None),
            ],
        },
    ];

    for test_case in test_cases {
        let settings = |value: &Value| -> BTreeMap<String, Value> {
            serde_json::from_value(value.clone()).expect("settings are an object")
        };
        let rows: Vec<SettingSource> = setting_sources(
            ("run_1", &settings(&test_case.recorded)),
            &settings(&test_case.settings),
        );
        let expected: Vec<SettingSource> = test_case
            .expected_rows
            .iter()
            .map(|(setting, var, value, run_value)| SettingSource {
                setting: (*setting).to_owned(),
                var: var.map(str::to_owned),
                value: value.clone(),
                run: "run_1".to_owned(),
                run_value: run_value.clone(),
            })
            .collect();
        assert_eq!(rows, expected, "{}", test_case.description);
    }
}
