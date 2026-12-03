use crate::command_connection::errors::CommandConnectionError;
use crate::command_connection::main::authored_warehouse::authored_warehouse;
use crate::command_connection::main::check_cli_warehouse::check_cli_warehouse;
use crate::command_connection::main::check_expanded_warehouse::check_expanded_warehouse;
use crate::command_connection::main::job_named_warehouse::job_named_warehouse;
use crate::command_connection::main::snowflake_key_warning::snowflake_key_warning;
use crate::command_connection::tests::helpers::message;
use crate::command_connection::tests::test_types::{
    CliWarehouseTestCase, ExpandedWarehouseTestCase, JobWarehouseTestCase, SnowflakeKeyTestCase,
};
use crate::command_connection::types::WarehouseNames;

#[test]
fn given_cli_warehouse_when_checking_then_matches_python_identifier_rules() {
    let test_cases = [
        CliWarehouseTestCase {
            description: "unquoted identifier with dollar",
            cli_warehouse: "ADHOC_WH$1",
            expected_message: None,
        },
        CliWarehouseTestCase {
            description: "quoted identifier with doubled quotes",
            cli_warehouse: "\"Adhoc \"\" WH\"",
            expected_message: None,
        },
        CliWarehouseTestCase {
            description: "blank value",
            cli_warehouse: "  ",
            expected_message: Some("--warehouse requires a warehouse name"),
        },
        CliWarehouseTestCase {
            description: "lone quote inside a quoted identifier",
            cli_warehouse: "\"a\"b\"",
            expected_message: Some(
                "--warehouse '\"a\"b\"' is not a valid Snowflake warehouse identifier",
            ),
        },
        CliWarehouseTestCase {
            description: "empty quoted identifier",
            cli_warehouse: "\"\"",
            expected_message: Some(
                "--warehouse '\"\"' is not a valid Snowflake warehouse identifier",
            ),
        },
        CliWarehouseTestCase {
            description: "space in an unquoted identifier",
            cli_warehouse: "bad wh",
            expected_message: Some(
                "--warehouse 'bad wh' is not a valid Snowflake warehouse identifier",
            ),
        },
        CliWarehouseTestCase {
            description: "non-ASCII letter",
            cli_warehouse: "wä",
            expected_message: Some(
                "--warehouse 'wä' is not a valid Snowflake warehouse identifier",
            ),
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            message(check_cli_warehouse(test_case.cli_warehouse)).as_deref(),
            test_case.expected_message,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_group_warehouse_name_when_resolving_then_it_maps_through_the_target_and_errors_name_the_setting()
 {
    let warehouses: WarehouseNames = [
        (
            "large".to_owned(),
            ("${wh}".to_owned(), "sqlbuild_project.toml"),
        ),
        (
            "small".to_owned(),
            ("LOCAL_WH".to_owned(), "sqlbuild_local.toml"),
        ),
    ]
    .into_iter()
    .collect();
    let test_cases = [
        ExpandedWarehouseTestCase {
            description: "a project name whose warehouse expands to a non-identifier names the warehouses entry",
            local_name: None,
            project_name: Some("large"),
            expanded: "bad wh",
            expected_result: Err(CommandConnectionError::User {
                code: Some("C261"),
                message: "sqlbuild_project.toml [targets.dev.warehouses] large resolves to 'bad wh', which is not a valid Snowflake warehouse identifier".to_owned(),
                help: Some("to use an unquoted identifier (or a double-quoted one such as \"Adhoc WH\"), set this in sqlbuild_project.toml:\n            [targets.dev.warehouses]\n            large = \"ADHOC_WH\"".to_owned()),
            }),
        },
        ExpandedWarehouseTestCase {
            description: "the local name wins over the project's, and maps to its own warehouse",
            local_name: Some("small"),
            project_name: Some("large"),
            expanded: "LOCAL_WH",
            expected_result: Ok(()),
        },
        ExpandedWarehouseTestCase {
            description: "a name the target does not define fails, listing the names it does",
            local_name: None,
            project_name: Some("medium"),
            expanded: "",
            expected_result: Err(CommandConnectionError::User {
                code: Some("C261"),
                message: "sqlbuild_project.toml [targets.dev] build_warehouse names warehouse 'medium', which target dev does not define".to_owned(),
                help: Some("use a name target dev defines (large, small), or add medium under [targets.dev.warehouses]".to_owned()),
            }),
        },
        ExpandedWarehouseTestCase {
            description: "no group name set resolves to nothing",
            local_name: None,
            project_name: None,
            expanded: "",
            expected_result: Ok(()),
        },
    ];

    for test_case in test_cases {
        let result: Result<(), CommandConnectionError> = authored_warehouse(
            ("dev", "build"),
            (
                test_case.local_name.map(str::to_owned),
                test_case.project_name.map(str::to_owned),
            ),
            &warehouses,
        )
        .and_then(|authored| {
            authored.map_or(Ok(()), |authored| {
                check_expanded_warehouse(&authored, test_case.expanded)
            })
        });
        assert_eq!(
            result, test_case.expected_result,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_connection_keys_when_warning_then_only_duckdb_snowflake_keys_are_listed() {
    let test_cases = [
        SnowflakeKeyTestCase {
            description: "sorted snowflake keys on duckdb",
            adapter_name: "duckdb",
            keys: &["warehouse", "database", "account"],
            expected_warning: Some(
                "Warning: DuckDB adapter is active, but connection contains Snowflake-like keys: account, warehouse. If this is a Snowflake local config, add `adapter = \"snowflake\"` at the top of sqlbuild_local.toml, before any section.",
            ),
        },
        SnowflakeKeyTestCase {
            description: "snowflake adapter never warns",
            adapter_name: "snowflake",
            keys: &["account"],
            expected_warning: None,
        },
    ];

    for test_case in test_cases {
        let keys: Vec<String> = test_case.keys.iter().map(|key| (*key).to_owned()).collect();
        assert_eq!(
            snowflake_key_warning(test_case.adapter_name, &keys).as_deref(),
            test_case.expected_warning,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_job_warehouse_name_when_resolving_then_it_maps_through_the_target_and_errors_name_the_job()
 {
    let warehouses: WarehouseNames = [(
        "large".to_owned(),
        ("PROD_WH__LARGE".to_owned(), "sqlbuild_project.toml"),
    )]
    .into_iter()
    .collect();
    let test_cases = [
        JobWarehouseTestCase {
            description: "a name the target defines maps to its warehouse",
            value: Some("large"),
            target: Some("prod"),
            expected_warehouse: Some("PROD_WH__LARGE"),
            expected_message: None,
        },
        JobWarehouseTestCase {
            description: "a raw warehouse is not a name the target defines",
            value: Some("PROD_WH__LARGE"),
            target: Some("prod"),
            expected_warehouse: None,
            expected_message: Some(
                "job orders_job names warehouse 'PROD_WH__LARGE', which target prod does not define",
            ),
        },
        JobWarehouseTestCase {
            description: "blank value",
            value: Some(" "),
            target: Some("prod"),
            expected_warehouse: None,
            expected_message: Some("job orders_job sets an empty warehouse name"),
        },
        JobWarehouseTestCase {
            description: "not text",
            value: None,
            target: Some("prod"),
            expected_warehouse: None,
            expected_message: Some("job orders_job sets a warehouse that is not text"),
        },
        JobWarehouseTestCase {
            description: "no selected target",
            value: Some("large"),
            target: None,
            expected_warehouse: None,
            expected_message: Some(
                "job orders_job sets a warehouse name, but no target is selected to look it up in",
            ),
        },
    ];

    for test_case in test_cases {
        let result = job_named_warehouse(
            "orders_job",
            test_case.value,
            test_case.target.map(|target| (target, &warehouses)),
        );
        let warehouse: Option<&str> = result.as_ref().ok().map(|found| found.warehouse.as_str());
        let message: Option<&str> = result.as_ref().err().map(|error| error.message());
        assert_eq!(
            (warehouse, message),
            (test_case.expected_warehouse, test_case.expected_message),
            "{}",
            test_case.description
        );
    }
}
