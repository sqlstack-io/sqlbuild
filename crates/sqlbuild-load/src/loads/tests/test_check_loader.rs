use crate::loads::main::check_loader::check_loader;
use crate::loads::models::LoaderDeclaration;
use crate::loads::tests::helpers::project_check;
use crate::loads::tests::test_types::{CheckLoaderTestCase, RenamedTableTestCase};
use sqlload::column_types::models::Warehouse;

#[test]
fn given_loader_options_when_checking_them_then_sqlload_reads_them_as_a_python_table() {
    let test_cases = [
        CheckLoaderTestCase {
            description: "the source's on_schema_change on the loader's table",
            connection: None,
            on_schema_change: Some("fail"),
            settings: "write_strategy = \"append\"\n",
            expected_result: Ok(
                "on_schema_change = \"fail\"\nwrite_strategy = \"append\"\n\n[columns]\nid = \"INTEGER\"\n",
            ),
        },
        CheckLoaderTestCase {
            description: "on_schema_change belongs to the source a loader fills",
            connection: None,
            on_schema_change: None,
            settings: "on_schema_change = \"ignore\"\n",
            expected_result: Err(
                "@loader can't set on_schema_change; set it on the source it fills, in its sources file",
            ),
        },
        CheckLoaderTestCase {
            description: "SQLLoad's table options, with the source's table and columns",
            connection: None,
            on_schema_change: None,
            settings: "write_strategy = \"merge\"\nunique_key = [\"id\"]\n",
            expected_result: Ok(
                "unique_key = [\"id\"]\nwrite_strategy = \"merge\"\n\n[columns]\nid = \"INTEGER\"\n",
            ),
        },
        CheckLoaderTestCase {
            description: "the retired table write strategy is refused",
            connection: None,
            on_schema_change: None,
            settings: "write_strategy = \"table\"\n",
            expected_result: Err(
                "unknown variant `table`, expected one of `append`, `merge`, `delete_insert`, `replace`\n\
                 in `sources.raw_orders.tables.raw_orders`",
            ),
        },
        CheckLoaderTestCase {
            description: "an option SQLLoad doesn't know",
            connection: None,
            on_schema_change: None,
            settings: "cursor_colum = \"id\"\n",
            expected_result: Err("unknown key \"cursor_colum\"; did you mean \"cursor_column\"?"),
        },
        CheckLoaderTestCase {
            description: "the columns belong to the source",
            connection: None,
            on_schema_change: None,
            settings: "columns = { id = \"INTEGER\" }\n",
            expected_result: Err(
                "@loader can't set columns; declare each column's type on the source it fills, in \
                 its sources file",
            ),
        },
        CheckLoaderTestCase {
            description: "a loader can't read a warehouse connection",
            on_schema_change: None,
            connection: Some("warehouse"),
            settings: "",
            expected_result: Err(
                "connection 'warehouse' sets no kind; loads and loaders read source connections",
            ),
        },
    ];
    for test_case in test_cases {
        let loader = LoaderDeclaration {
            name: "raw_orders".to_owned(),
            module: "python/nodes/loaders/raw_orders.py".to_owned(),
            connection: test_case.connection.map(str::to_owned),
            settings: toml::from_str(test_case.settings).expect("settings"),
            columns: vec![("id".to_owned(), "INTEGER".to_owned())],
            table: "raw_orders".to_owned(),
            on_schema_change: test_case.on_schema_change.map(str::to_owned),
            fills_source: true,
        };
        let checked: Result<String, String> = check_loader(&project_check(), &loader)
            .map(|table| toml::to_string(&table).expect("table"))
            .map_err(|problem| problem.message);
        assert_eq!(
            checked.as_deref().map_err(String::as_str),
            test_case.expected_result,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_source_table_name_when_checking_its_loader_then_one_that_snake_case_loads_as_another_relation_is_refused()
 {
    let test_cases = [
        RenamedTableTestCase {
            description: "a mixed-case name loads under another name, on a warehouse that folds case",
            warehouse: Warehouse::DuckDb,
            table: "RawMetrics",
            settings: "write_strategy = \"replace\"\n",
            fills_source: true,
            expected_result: Err(
                "source 'raw_metrics' names its table RawMetrics, which the @loader's snake_case \
                 naming loads as raw_metrics, another table in DuckDB; set `table: raw_metrics` in \
                 its sources file, or set naming=\"source\" on the @loader",
            ),
        },
        RenamedTableTestCase {
            description: "an upper-case name folds to the same relation on Snowflake",
            warehouse: Warehouse::Snowflake,
            table: "RAW_METRICS",
            settings: "write_strategy = \"replace\"\n",
            fills_source: true,
            expected_result: Ok(()),
        },
        RenamedTableTestCase {
            description: "naming = \"source\" loads the name as the source writes it",
            warehouse: Warehouse::DuckDb,
            table: "RawMetrics",
            settings: "write_strategy = \"replace\"\nnaming = \"source\"\n",
            fills_source: true,
            expected_result: Ok(()),
        },
        RenamedTableTestCase {
            description: "BigQuery's table names are case-sensitive, and naming = \"source\" lowers them",
            warehouse: Warehouse::BigQuery,
            table: "RAW_METRICS",
            settings: "write_strategy = \"replace\"\n",
            fills_source: true,
            expected_result: Err(
                "source 'raw_metrics' names its table RAW_METRICS, which the @loader's snake_case \
                 naming loads as raw_metrics, another table in BigQuery; set `table: raw_metrics` \
                 in its sources file",
            ),
        },
        RenamedTableTestCase {
            description: "a self-managed loader writes the table it names",
            warehouse: Warehouse::DuckDb,
            table: "RawMetrics",
            settings: "",
            fills_source: true,
            expected_result: Ok(()),
        },
        RenamedTableTestCase {
            description: "an intermediate loader set to snake_case would lose its relation's leading __",
            warehouse: Warehouse::DuckDb,
            table: "__loader__raw_metrics",
            settings: "write_strategy = \"replace\"\nnaming = \"snake_case\"\n",
            fills_source: false,
            expected_result: Err(
                "its destination names the table __loader__raw_metrics, which the @loader's \
                 snake_case naming loads as loader__raw_metrics, another table in DuckDB; name \
                 the table loader__raw_metrics in destination=, or set naming=\"source\" on the \
                 @loader",
            ),
        },
        RenamedTableTestCase {
            description: "an intermediate loader keeps its names unless it sets naming",
            warehouse: Warehouse::DuckDb,
            table: "RawMetrics",
            settings: "write_strategy = \"replace\"\n",
            fills_source: false,
            expected_result: Ok(()),
        },
    ];
    for test_case in test_cases {
        let loader = LoaderDeclaration {
            name: "raw_metrics".to_owned(),
            module: "python/nodes/loaders/raw_metrics.py".to_owned(),
            connection: None,
            settings: toml::from_str(test_case.settings).expect("settings"),
            columns: Vec::new(),
            table: test_case.table.to_owned(),
            on_schema_change: None,
            fills_source: test_case.fills_source,
        };
        let check = crate::loads::models::LoadCheck {
            warehouse: test_case.warehouse,
            ..project_check()
        };
        let checked: Result<(), String> = check_loader(&check, &loader)
            .map(|_| ())
            .map_err(|problem| problem.message);
        assert_eq!(
            checked.as_ref().map_err(String::as_str),
            test_case
                .expected_result
                .as_ref()
                .map_err(|message| *message),
            "{}",
            test_case.description
        );
    }
}
