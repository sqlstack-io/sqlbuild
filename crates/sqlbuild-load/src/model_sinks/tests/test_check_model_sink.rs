use sqlload::column_types::models::Warehouse;

use crate::model_sinks::main::check_model_sink::check_model_sink;
use crate::model_sinks::models::ModelSinkDeclaration;
use crate::model_sinks::tests::test_types::CheckModelSinkTestCase;

const SNOWFLAKE: (Warehouse, bool) = (Warehouse::Snowflake, false);
const CLICKHOUSE: &str = "[clickhouse_prod]\nkind = 'clickhouse'\nhost = 'serving.example.com'\n\
                          user = 'loader'\npassword = '${ENV:CLICKHOUSE_PASSWORD}'\n";
const DUCKDB: &str = "[archive]\nkind = 'duckdb'\ndatabase = 'archive.duckdb'\n\n\
                      [scratch]\nkind = 'duckdb'\ndatabase = ':memory:'\n\n\
                      [md_serving]\nkind = 'motherduck'\ndatabase = 'md:serving'\n\n\
                      [md_account]\nkind = 'motherduck'\n\n\
                      [md_staged]\nkind = 'motherduck'\ndatabase = 'serving'\n\
                      load_method = { type = 'external_stage', url = 's3://bucket/stage/' }\n\n\
                      [md_long]\nkind = 'motherduck'\ndatabase = 'motherduck:serving'\n\n\
                      [md_upper]\nkind = 'motherduck'\ndatabase = 'MD:serving?attach_mode=single'\n\n\
                      [md_token]\nkind = 'motherduck'\n\
                      database = 'MD:serving?motherduck_token=s3cr3t&attach_mode=single'\n\n\
                      [md_bare]\nkind = 'motherduck'\ndatabase = 'serving'\n\n\
                      [duck_md]\nkind = 'duckdb'\ndatabase = 'md:serving'\n\n\
                      [duck_md_long]\nkind = 'duckdb'\ndatabase = 'MotherDuck:serving'\n";
const READ_ONLY: &str =
    "[read_only]\nkind = 'duckdb'\ndatabase = 'archive.duckdb'\nread_only = true\n";
const NAMELESS: &str = "[nameless]\nkind = 'duckdb'\n";
const FILES: &str = "[files]\nkind = 'filesystem'\nroot = '/srv/delivered'\n";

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
            settings: "write_strategy = 'replace'\n",
            warehouse: (Warehouse::DuckDb, true),
            expected_success: true,
            expected_fragment: "",
        },
        CheckModelSinkTestCase {
            description: "a sink whose entry sets no write_strategy is refused, naming the entry and \
                          the line to add",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "the MODEL header's sinks entry `to serving` sets no write_strategy, and \
                 SQLLoad doesn't choose one. Fix: add write_strategy replace to it; or choose append, \
                 or merge with a unique_key",
        },
        CheckModelSinkTestCase {
            description: "a sink with a cursor but no write_strategy is told to merge on a key",
            connections: CLICKHOUSE,
            target: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            settings: "cursor_column = 'updated_at'\n",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "Fix: add write_strategy merge, unique_key [the key columns] to it; or \
                 choose delete_insert or append",
        },
        CheckModelSinkTestCase {
            description: "a folder sink with a cursor but no write_strategy is told a strategy a \
                          folder takes, not merge",
            connections: FILES,
            target: "connection = 'files'\n",
            settings: "cursor_column = 'updated_at'\n",
            warehouse: SNOWFLAKE,
            expected_success: false,
            expected_fragment: "Fix: add write_strategy delete_insert to it; or choose append, which",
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
        CheckModelSinkTestCase {
            description: "a sink into a DuckDB file passes, written through a session",
            connections: DUCKDB,
            target: "connection = 'archive'\nloader_schema = 'default'\n",
            settings: "write_strategy = 'replace'\n",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: true,
            expected_fragment: "",
        },
        CheckModelSinkTestCase {
            description: "a DuckDB file sink merging on a key passes from a Snowflake model",
            connections: DUCKDB,
            target: "connection = 'archive'\nloader_schema = 'default'\n",
            settings: "write_strategy = 'merge'\nunique_key = ['customer_id']\n",
            warehouse: SNOWFLAKE,
            expected_success: true,
            expected_fragment: "",
        },
        CheckModelSinkTestCase {
            description: "a sink into a MotherDuck database is refused until it is supported",
            connections: DUCKDB,
            target: "connection = 'md_serving'\nloader_schema = 'default'\n",
            settings: "write_strategy = 'append'\n",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[targets.prod.sinks.serving] loads into connection 'md_serving', but \
                 sinks into MotherDuck connections aren't supported yet",
        },
        CheckModelSinkTestCase {
            description: "a bare MotherDuck database name gets the same refusal, not a prefix one",
            connections: DUCKDB,
            target: "connection = 'md_bare'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "sinks into MotherDuck connections aren't supported yet",
        },
        CheckModelSinkTestCase {
            description: "a MotherDuck database written motherduck: is refused, naming md:",
            connections: DUCKDB,
            target: "connection = 'md_long'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[connections.md_long] database \"motherduck:serving\" has a prefix \
                 SQLBuild's MotherDuck connection doesn't open: write it as \"md:serving\"",
        },
        CheckModelSinkTestCase {
            description: "a MotherDuck database written MD: is refused, naming md: with its options",
            connections: DUCKDB,
            target: "connection = 'md_upper'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "write it as \"md:serving?attach_mode=single\"",
        },
        CheckModelSinkTestCase {
            description: "a refused MotherDuck prefix hides the token its options carry",
            connections: DUCKDB,
            target: "connection = 'md_token'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "database \"MD:serving?motherduck_token=***&attach_mode=single\" \
                 has a prefix SQLBuild's MotherDuck connection doesn't open: write it as \
                 \"md:serving?motherduck_token=***&attach_mode=single\"",
        },
        CheckModelSinkTestCase {
            description: "a DuckDB sink connection key SQLLoad doesn't know gets SQLLoad's message",
            connections: READ_ONLY,
            target: "connection = 'read_only'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[connections.read_only] unknown field `read_only`",
        },
        CheckModelSinkTestCase {
            description: "a DuckDB sink connection without a database gets SQLLoad's message",
            connections: NAMELESS,
            target: "connection = 'nameless'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[connections.nameless] missing field `database`",
        },
        CheckModelSinkTestCase {
            description: "a DuckDB sink naming a database fails: it writes the connection's own",
            connections: DUCKDB,
            target: "connection = 'archive'\nloader_schema = 'default'\ndatabase = 'other'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[targets.prod.sinks.serving] sets database, but the connection picks \
                 the file a sink writes: drop database here and set database in \
                 [connections.archive]",
        },
        CheckModelSinkTestCase {
            description: "a sink into an in-memory DuckDB database fails",
            connections: DUCKDB,
            target: "connection = 'scratch'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[targets.prod.sinks.serving] loads into connection 'scratch', an \
                 in-memory DuckDB database, so its table would vanish when the build ends: point \
                 database in [connections.scratch] at a file, such as \"scratch.duckdb\"",
        },
        CheckModelSinkTestCase {
            description: "a DuckDB connection whose database is md: is refused as MotherDuck, not \
                          written to a local file of that name",
            connections: DUCKDB,
            target: "connection = 'duck_md'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[targets.prod.sinks.serving] loads into connection 'duck_md', but \
                 sinks into MotherDuck connections aren't supported yet",
        },
        CheckModelSinkTestCase {
            description: "a DuckDB connection whose database is MotherDuck: in another case is \
                          refused the same way",
            connections: DUCKDB,
            target: "connection = 'duck_md_long'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[targets.prod.sinks.serving] loads into connection 'duck_md_long', \
                 but sinks into MotherDuck connections aren't supported yet",
        },
        CheckModelSinkTestCase {
            description: "a MotherDuck sink whose connection names no database fails",
            connections: DUCKDB,
            target: "connection = 'md_account'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "[targets.prod.sinks.serving] loads into MotherDuck, which attaches every \
                 database in the account: name the database in [connections.md_account]",
        },
        CheckModelSinkTestCase {
            description: "a MotherDuck sink staging its rows externally fails",
            connections: DUCKDB,
            target: "connection = 'md_staged'\nloader_schema = 'default'\n",
            settings: "",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "loads into connection 'md_staged' with load_method external_stage, which \
                 a sink can't take",
        },
        CheckModelSinkTestCase {
            description: "a DuckDB sink's table key SQLLoad doesn't take gets SQLLoad's message",
            connections: DUCKDB,
            target: "connection = 'archive'\nloader_schema = 'default'\n",
            settings: "write_strategy = 'merge'\n",
            warehouse: (Warehouse::DuckDb, false),
            expected_success: false,
            expected_fragment: "unique_key",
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
