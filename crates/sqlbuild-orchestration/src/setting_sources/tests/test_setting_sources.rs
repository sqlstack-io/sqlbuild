use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::setting_sources::main::setting_sources::setting_sources;
use crate::setting_sources::tests::test_types::SettingSourcesTestCase;

#[test]
fn given_a_command_starting_from_a_past_run_when_its_settings_are_traced_then_each_names_its_value_and_the_runs()
 {
    let test_cases = [
        SettingSourcesTestCase {
            description: "a typed flag shows the run's value it replaced, and an untyped one the run's own",
            recorded: json!({"full_refresh": true, "warehouse": "WH_S"}),
            settings: json!({"full_refresh": true, "warehouse": "WH_L"}),
            expected_sources: json!([
                {"setting": "full_refresh", "value": true, "run": "run_1", "run_value": true},
                {"setting": "warehouse", "value": "WH_L", "run": "run_1", "run_value": "WH_S"},
            ]),
        },
        SettingSourcesTestCase {
            description: "vars trace key by key, keeping the run's other keys",
            recorded: json!({"vars": {"day": 7, "note": "late run"}}),
            settings: json!({"vars": {"day": 30, "note": "late run"}}),
            expected_sources: json!([
                {"setting": "vars", "var": "day", "value": 30, "run": "run_1", "run_value": 7},
                {"setting": "vars", "var": "note", "value": "late run", "run": "run_1", "run_value": "late run"},
            ]),
        },
        SettingSourcesTestCase {
            description: "a typed cursor replaces the run's other kind of cursor, which shows with no value",
            recorded: json!({"start_cursor_ts": "2026-12-01T00:00:00+00:00"}),
            settings: json!({"start_cursor_int": 5}),
            expected_sources: json!([
                {"setting": "start_cursor_int", "value": 5, "run": "run_1", "run_value": null},
                {"setting": "start_cursor_ts", "value": null, "run": "run_1", "run_value": "2026-12-01T00:00:00+00:00"},
            ]),
        },
        SettingSourcesTestCase {
            description: "vars the run never had come from the command line alone",
            recorded: json!({"no_tests": true}),
            settings: json!({"no_tests": true, "vars": {"day": 30}}),
            expected_sources: json!([
                {"setting": "no_tests", "value": true, "run": "run_1", "run_value": true},
                {"setting": "vars", "var": "day", "value": 30, "run": "run_1", "run_value": null},
            ]),
        },
    ];

    for test_case in test_cases {
        let recorded: BTreeMap<String, Value> =
            serde_json::from_value(test_case.recorded.clone()).expect("recorded settings");
        let settings: BTreeMap<String, Value> =
            serde_json::from_value(test_case.settings.clone()).expect("settings");
        assert_eq!(
            serde_json::to_value(setting_sources(("run_1", &recorded), &settings))
                .expect("sources serialize"),
            test_case.expected_sources,
            "{}",
            test_case.description
        );
    }
}
