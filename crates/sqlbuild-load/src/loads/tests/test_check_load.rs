use crate::loads::main::check_load::check_load;
use crate::loads::models::{LoadCheck, LoadDeclaration};
use crate::loads::tests::helpers::{checked, project_check};
use crate::loads::tests::test_types::{CheckLoadTestCase, TemplatedLoadCheckTestCase};
use crate::source_connections::models::TemplatedSetting;

#[test]
fn given_load_settings_when_checking_them_then_sqlload_reads_them_with_the_listed_sources_columns()
{
    let test_cases = [
        CheckLoadTestCase {
            description: "a listed source's on_schema_change goes to its table",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.orders\"]\n",
            sources: &[("shop__orders", &[])],
            source_tables: &[],
            on_schema_change: Some("fail"),
            expected_result: Ok("{ \"public.orders\" = { on_schema_change = \"fail\" } }"),
        },
        CheckLoadTestCase {
            description: "the load's table can't set on_schema_change its source sets",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.orders\"]\n\n[tables.\"public.orders\"]\non_schema_change = \"ignore\"\n",
            sources: &[("shop__orders", &[])],
            source_tables: &[],
            on_schema_change: Some("fail"),
            expected_result: Err((
                "source 'shop__orders' sets on_schema_change, so the load's table can't; keep it on the source",
                &["tables", "public.orders", "on_schema_change"],
            )),
        },
        CheckLoadTestCase {
            description: "a literal include hands a listed source's column types to its table",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.orders\"]\n",
            sources: &[("shop__orders", &[("id", "INTEGER")])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Ok("{ \"public.orders\" = { columns = { id = \"INTEGER\" } } }"),
        },
        CheckLoadTestCase {
            description: "a pattern leaves the listed sources to the plan",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.*\"]\n",
            sources: &[("shop__anything", &[("id", "INTEGER")])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Ok(""),
        },
        CheckLoadTestCase {
            description: "a listed source no literal include loads into",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.orders\"]\n",
            sources: &[("shop__carts", &[])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Err((
                "source 'shop__carts' matches no table the load 'shop' includes; its tables load \
                 into shop__orders",
                &["include"],
            )),
        },
        CheckLoadTestCase {
            description: "a renamed table hands its columns from the source named after it",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.entry_state\"]\n\
                       [tables.\"public.entry_state\"]\nname = \"entry_state_raw\"\n",
            sources: &[("entry_state_raw", &[("id", "INTEGER")])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Ok(
                "{ \"public.entry_state\" = { columns = { id = \"INTEGER\" }, name = \"entry_state_raw\" } }",
            ),
        },
        CheckLoadTestCase {
            description: "a source's table: picks the table it reads",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.orders\"]\n",
            sources: &[("orders", &[("id", "INTEGER")])],
            source_tables: &[("orders", "shop__orders")],
            on_schema_change: None,
            expected_result: Ok("{ \"public.orders\" = { columns = { id = \"INTEGER\" } } }"),
        },
        CheckLoadTestCase {
            description: "a renamed table no source reads",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.entry_state\"]\n\
                       [tables.\"public.entry_state\"]\nname = \"entry_state_raw\"\n",
            sources: &[("entry_state", &[])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Err((
                "source 'entry_state' matches no table the load 'shop' includes; its tables load \
                 into entry_state_raw",
                &["include"],
            )),
        },
        CheckLoadTestCase {
            description: "a renamed table with no source at all",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.*\"]\n\
                       [tables.\"public.entry_state\"]\nname = \"entry_state_raw\"\n",
            sources: &[("shop__orders", &[])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Err((
                "the load's table 'public.entry_state' loads into 'entry_state_raw', which no \
                 source reads; list a source named 'entry_state_raw', or one with `table: \
                 entry_state_raw`, under `sources:`",
                &["tables", "public.entry_state", "name"],
            )),
        },
        CheckLoadTestCase {
            description: "a source's table: no literal include loads into",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.orders\"]\n",
            sources: &[("states", &[])],
            source_tables: &[("states", "entry_states")],
            on_schema_change: None,
            expected_result: Err((
                "source 'states' (table 'entry_states') matches no table the load 'shop' \
                 includes; its tables load into shop__orders",
                &["include"],
            )),
        },
        CheckLoadTestCase {
            description: "under a pattern, a table neither renamed nor named after the load",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.*\"]\n\
                       [tables.\"public.entry_state\"]\nname = \"entry_state_raw\"\n",
            sources: &[("entry_state_raw", &[("id", "INTEGER")]), ("states", &[])],
            source_tables: &[("states", "entry_states")],
            on_schema_change: None,
            expected_result: Err((
                "source 'states' (table 'entry_states') matches no table the load 'shop' \
                 includes; its tables load into entry_state_raw, shop__<table>",
                &["include"],
            )),
        },
        CheckLoadTestCase {
            description: "under a pattern, a renamed table still takes its source's columns",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.*\"]\n\
                       [tables.\"public.entry_state\"]\nname = \"entry_state_raw\"\n",
            sources: &[
                ("entry_state_raw", &[("id", "INTEGER")]),
                ("shop__orders", &[]),
            ],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Ok(
                "{ \"public.entry_state\" = { columns = { id = \"INTEGER\" }, name = \"entry_state_raw\" } }",
            ),
        },
        CheckLoadTestCase {
            description: "a one-table files load hands its source's column types to its table",
            settings: "kind = \"files\"\nconnection = \"landing\"\npath = \"orders/\"\nformat = \"csv\"\n\
                       table_name = \"shop__orders\"\n",
            sources: &[("shop__orders", &[("id", "BIGINT"), ("big", "UBIGINT")])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Ok(
                "{ shop = { columns = { big = 'native(\"UBIGINT\")', id = \"BIGINT\" } } }",
            ),
        },
        CheckLoadTestCase {
            description: "a one-table files load hands its types to the source naming its table in another case",
            settings: "kind = \"files\"\nconnection = \"landing\"\npath = \"orders/\"\nformat = \"csv\"\n\
                       table_name = \"Shop_Orders\"\n",
            sources: &[("shop_orders", &[("id", "BIGINT")])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Ok("{ shop = { columns = { id = \"BIGINT\" } } }"),
        },
        CheckLoadTestCase {
            description: "a one-table files load leaves a source it doesn't fill to the plan",
            settings: "kind = \"files\"\nconnection = \"landing\"\npath = \"orders/\"\nformat = \"csv\"\n\
                       table_name = \"shop__orders\"\n",
            sources: &[("shop__refunds", &[("id", "BIGINT")])],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Ok(""),
        },
        CheckLoadTestCase {
            description: "a load can't read a warehouse connection",
            settings: "kind = \"postgres\"\nconnection = \"warehouse\"\ninclude = [\"public.orders\"]\n",
            sources: &[],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Err((
                "connection 'warehouse' sets no kind; loads and loaders read source connections",
                &["connection"],
            )),
        },
        CheckLoadTestCase {
            description: "column types belong to the sources",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.orders\"]\n\
                       [tables.\"public.orders\"]\ncolumns = { id = \"INTEGER\" }\n",
            sources: &[],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Err((
                "a load's tables can't set columns; declare each column's type on the source \
                 the table loads into, under `sources:`",
                &["tables", "public.orders", "columns"],
            )),
        },
        CheckLoadTestCase {
            description: "an unknown kind gets SQLLoad's message, its path under load",
            settings: "kind = \"postgress\"\nconnection = \"shop_db\"\n",
            sources: &[],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Err((
                "unknown variant `postgress`, expected one of `postgres`, `postgres_cdc`, \
                 `files`, `snowflake`, `odbc`, `bigquery`, `databricks`, `duckdb`, `motherduck`, \
                 `session`, `python`, `google_sheets`\nin `load.kind`",
                &["kind"],
            )),
        },
        CheckLoadTestCase {
            description: "an unknown setting gets SQLLoad's message, named under load",
            settings: "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.orders\"]\n\
                       [tables.\"public.orders\"]\nwrite_strategi = \"merge\"\n",
            sources: &[],
            source_tables: &[],
            on_schema_change: None,
            expected_result: Err((
                "unknown key \"write_strategi\" in [load.tables.\"public.orders\"]; did you mean \
                 \"write_strategy\"?",
                &["tables", "public.orders", "write_strategi"],
            )),
        },
    ];
    for test_case in test_cases {
        let result = checked(
            test_case.settings,
            (test_case.sources, test_case.source_tables),
            test_case.on_schema_change,
        );
        assert_eq!(
            result
                .as_ref()
                .map(String::as_str)
                .map_err(|(message, path)| (message.as_str(), path.clone())),
            test_case.expected_result.map_err(|(message, path)| (
                message,
                path.iter().map(|segment| (*segment).to_owned()).collect()
            )),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_source_connection_setting_written_as_a_template_when_checking_a_load_then_only_a_known_value_is_checked()
 {
    let test_cases = [
        TemplatedLoadCheckTestCase {
            description: "a value compile didn't know waits for the load to connect",
            volume: "${ENV:LAKE_VOLUME}",
            resolved: false,
            expected_result: Ok(()),
        },
        TemplatedLoadCheckTestCase {
            description: "a known value SQLLoad refuses names the template it was read from",
            volume: "landing",
            resolved: true,
            expected_result: Err(
                "[connections.lake] volume \"landing\" must be CATALOG.SCHEMA.VOLUME, an existing \
                 Unity Catalog volume (read from ${ENV:LAKE_VOLUME})",
            ),
        },
    ];
    let load = LoadDeclaration {
        name: "shop".to_owned(),
        depends_on: Vec::new(),
        settings: toml::from_str(
            "kind = \"postgres\"\nconnection = \"shop_db\"\ninclude = [\"public.*\"]\n",
        )
        .expect("settings"),
        sources: Vec::new(),
    };
    for test_case in test_cases {
        let mut connections: toml::Table = project_check().connections;
        connections.extend(
            toml::from_str::<toml::Table>(&format!(
                "[lake]\nkind = \"databricks\"\nserver_hostname = \"dbc-1.cloud.databricks.com\"\n\
                 client_id = \"reader\"\nclient_secret = \"secret\"\ncatalog = \"main\"\n\
                 http_path = \"/sql/1.0/warehouses/abc123\"\nvolume = \"{}\"\n",
                test_case.volume
            ))
            .expect("connection"),
        );
        let check = LoadCheck {
            connections,
            templated: vec![TemplatedSetting {
                connection: "lake".to_owned(),
                key: "volume".to_owned(),
                template: "${ENV:LAKE_VOLUME}".to_owned(),
                resolved: test_case.resolved,
            }],
            ..project_check()
        };
        let checked: Result<(), String> = check_load(&check, &load)
            .map(|_| ())
            .map_err(|problem| problem.message);
        assert_eq!(
            checked.as_ref().copied().map_err(String::as_str),
            test_case.expected_result,
            "{}",
            test_case.description
        );
    }
}
