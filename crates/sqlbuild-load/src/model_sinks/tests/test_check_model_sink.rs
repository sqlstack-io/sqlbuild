use sqlload::column_types::models::Warehouse;

use crate::model_sinks::main::check_model_sink::check_model_sink;
use crate::model_sinks::models::ModelSinkDeclaration;
use crate::model_sinks::tests::test_types::CheckModelSinkTestCase;

const SNOWFLAKE: (Warehouse, bool) = (Warehouse::Snowflake, false);
const CLICKHOUSE: &str = "[clickhouse_prod]\nkind = 'clickhouse'\nhost = 'serving.example.com'\n\
                          user = 'loader'\npassword = '${ENV:CLICKHOUSE_PASSWORD}'\n";

#[test]
fn given_model_sink_keys_when_checking_them_then_sqlload_decides() {
    let test_cases = [
        CheckModelSinkTestCase {
            description: "a ClickHouse sink replacing its table passes",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "write_strategy = 'replace'\n",
            warehouse: SNOWFLAKE,
            expected_success: true,
            expected_fragment: "",
        },
        CheckModelSinkTestCase {
            description: "a ClickHouse sink naming a database gets SQLLoad's message",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\ndatabase = 'serving'\n",
            settings: "",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "[targets.prod.sinks.serving] loads into ClickHouse, which has no level above its \
                 databases: drop database and name the ClickHouse database in loader_schema",
        },
        CheckModelSinkTestCase {
            description: "a write strategy SQLLoad doesn't know gets SQLLoad's message",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "write_strategy = 'upsert'\n",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "unknown variant `upsert`, expected one of `append`, `merge`, `delete_insert`, \
                 `replace`\nin the MODEL header's sinks entry `to serving`",
        },
        CheckModelSinkTestCase {
            description: "a table key SQLLoad doesn't know, on a table the model doesn't name, \
                          gets SQLLoad's message",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "write_stratgy = 'replace'\n",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "unknown key \"write_stratgy\" in the MODEL header's sinks entry \
                 `to serving`; did you mean \"write_strategy\"?",
        },
        CheckModelSinkTestCase {
            description: "a coalesced cursor passes, as a warehouse source's does",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "write_strategy = 'merge'\nunique_key = ['customer_id']\n\
                       cursor_column = ['updated_at', 'created_at']\n",
            warehouse: SNOWFLAKE,
            expected_success: true,
            expected_fragment: "",
        },
        CheckModelSinkTestCase {
            description: "a target key SQLLoad doesn't know gets SQLLoad's message",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\nschema = 'x'\n",
            settings: "",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "unknown field `schema`, expected one of `connection`, `database`",
        },
        CheckModelSinkTestCase {
            description: "a sink naming a connection SQLLoad doesn't have gets SQLLoad's message",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_dev'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "clickhouse_dev",
        },
        CheckModelSinkTestCase {
            description: "a warehouse sink without loader_schema gets SQLLoad's message",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\n",
            settings: "",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "[targets.prod.sinks.serving] needs a loader_schema",
        },
        CheckModelSinkTestCase {
            description: "a sink of a MotherDuck model passes",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, true),
            expected_success: true,
            expected_fragment: "",
        },
        CheckModelSinkTestCase {
            description: "a sink of a ClickHouse model gets SQLLoad's refusal to read it",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::ClickHouse, false),
            expected_success: false,
            expected_fragment: "the model's warehouse: a clickhouse session can't be read as a source yet",
        },
        CheckModelSinkTestCase {
            description: "a sink of a Postgres model gets SQLLoad's refusal to read it",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::Postgres, false),
            expected_success: false,
            expected_fragment: "the model's warehouse: a postgres session can't be read as a source yet",
        },
    ];

    for test_case in test_cases {
        let sink = ModelSinkDeclaration {
            model: "orders".to_owned(),
            sink: "serving".to_owned(),
            target: "prod".to_owned(),
            target_keys: toml::from_str(test_case.target).expect("target"),
            table: "orders_summary".to_owned(),
            settings: toml::from_str(test_case.settings).expect("settings"),
            warehouse: test_case.warehouse,
        };
        let connections: toml::Table = toml::from_str(test_case.connections).expect("connections");

        let outcome = check_model_sink(&connections, &sink);

        assert_eq!(
            outcome.is_ok(),
            test_case.expected_success,
            "{}: {outcome:?}",
            test_case.description
        );
        assert!(
            outcome
                .as_ref()
                .err()
                .is_none_or(|message| message.contains(test_case.expected_fragment)),
            "{}: {outcome:?}",
            test_case.description
        );
        assert!(
            outcome
                .as_ref()
                .err()
                .is_none_or(|message| !message.contains("sqlbuild_model_warehouse")),
            "{}: {outcome:?}",
            test_case.description
        );
        assert!(
            outcome.as_ref().ok().is_none_or(|destinations| {
                destinations
                    .iter()
                    .map(|destination| destination.place.to_string())
                    .eq(["default.orders_summary".to_owned()])
            }),
            "{}: {outcome:?}",
            test_case.description
        );
    }
}
