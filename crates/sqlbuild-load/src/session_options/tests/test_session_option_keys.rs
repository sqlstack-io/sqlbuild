use serde_json::Value;
use sqlload::adapters::session::main::session_options_schema::session_options_schema;

use crate::session_options::main::session_option_keys::session_option_keys;
use crate::session_options::tests::test_types::{
    SessionOptionKeysTestCase, SessionOptionsShapeTestCase,
};

/// The loads SQLBuild runs through a session: a `load:`'s sources and a `@loader`'s Python tables.
const LOADS: [&str; 2] = ["sources", "python_tables"];

#[test]
fn given_an_adapter_and_a_kind_of_load_when_reading_its_session_keys_then_the_pinned_sqlload_lists_them()
 {
    let test_cases = [
        SessionOptionKeysTestCase {
            description: "a Snowflake load stages by the connection's load_method, and reads covered files in place from its file_stage",
            adapter: "snowflake",
            loads: "sources",
            expected_keys: &["load_method", "file_stage"],
        },
        SessionOptionKeysTestCase {
            description: "a Snowflake @loader's rows stage by it too",
            adapter: "snowflake",
            loads: "python_tables",
            expected_keys: &["load_method"],
        },
        SessionOptionKeysTestCase {
            description: "a MotherDuck @loader takes its load_method",
            adapter: "motherduck",
            loads: "python_tables",
            expected_keys: &["load_method"],
        },
        SessionOptionKeysTestCase {
            description: "a Databricks load stages in the connection's volume",
            adapter: "databricks",
            loads: "sources",
            expected_keys: &["volume"],
        },
        SessionOptionKeysTestCase {
            description: "a DuckDB session takes no options",
            adapter: "duckdb",
            loads: "sources",
            expected_keys: &[],
        },
        SessionOptionKeysTestCase {
            description: "an adapter SQLLoad has no session for takes none",
            adapter: "trino",
            loads: "sources",
            expected_keys: &[],
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            session_option_keys(test_case.adapter, test_case.loads),
            test_case.expected_keys,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_the_pinned_sqlload_s_session_schema_when_reading_every_option_then_each_reaches_the_loads_it_names()
 {
    let schema: Value = session_options_schema();
    let adapters = schema["properties"].as_object();
    let mut unread: Vec<String> = Vec::new();
    unread.extend(
        adapters
            .is_none_or(serde_json::Map::is_empty)
            .then(|| "the schema lists no adapters".to_owned()),
    );
    for (adapter, options) in adapters.into_iter().flatten() {
        let name: &str = options["$ref"].as_str().unwrap_or_default();
        let definition: &Value = &schema["$defs"][name.trim_start_matches("#/$defs/")];
        let declared = definition["properties"].as_object().into_iter().flatten();
        let applies = declared.flat_map(|(key, option)| {
            let loads = option["x-sqlload-applies-to"].as_array().cloned();
            loads
                .unwrap_or_default()
                .into_iter()
                .map(move |load| (key.clone(), load))
        });
        let unknown_shape = definition.get("type") != Some(&Value::from("object"));
        unread.extend(unknown_shape.then(|| format!("{adapter}: not an object schema")));
        unread.extend(
            applies
                .filter(|(key, load)| {
                    !LOADS.iter().any(|known| load == known)
                        || !session_option_keys(adapter, load.as_str().unwrap_or_default())
                            .contains(key)
                })
                .map(|(key, load)| format!("{adapter}.{key} for {load}")),
        );
        let undeclared = definition["properties"].as_object().into_iter().flatten();
        unread.extend(
            undeclared
                .filter(|(_, option)| !option["x-sqlload-applies-to"].is_array())
                .map(|(key, _)| format!("{adapter}.{key} names no loads as a list")),
        );
    }
    let test_cases = [SessionOptionsShapeTestCase {
        description: "every session option the pinned SQLLoad publishes reaches the loads it names; \
                      a new kind of load or schema shape needs SQLBuild to pass it on",
        expected_unread: &[],
    }];
    for test_case in test_cases {
        assert_eq!(
            unread, test_case.expected_unread,
            "{}",
            test_case.description
        );
    }
}
