use std::path::PathBuf;

use crate::cli_text::models::CliStyle;
use crate::scenario_command::main::build_local_runtime_artifacts::build_local_runtime_artifacts;
use crate::scenario_command::main::build_runtime_artifacts::build_runtime_artifacts;
use crate::scenario_command::main::render_namespace_line::render_namespace_line;
use crate::scenario_command::main::render_retained_section::render_retained_section;
use crate::scenario_command::main::scenario_steps::scenario_steps;
use crate::scenario_command::models::{
    AssertionRow, ExpectedRow, FixtureStatements, FunctionStatements, LocalRuntimeInputs,
    ModelArtifactEntry, NamedStatements, ScenarioNamespace, ScenarioResultRow,
    WarehouseRuntimeInputs,
};
use crate::scenario_command::tests::helpers::{
    artifact_pairs, child, coded, expectation_sql, expected_pairs, failing_result_row, statements,
};
use crate::scenario_command::tests::test_types::{
    ChildRowsTestCase, LocalArtifactsTestCase, NamespaceLineTestCase, RetainedTestCase,
    WarehouseArtifactsTestCase,
};
use crate::test_command::main::expectation_child_rows::expectation_child_rows;

const PLAIN: CliStyle = CliStyle { use_color: false };
const ASSERTION_SQL: &str = "SELECT COUNT(*) FROM (SELECT * FROM t WHERE x < 0) AS __scenario_assertion_failures;\n\nSELECT * FROM (SELECT * FROM t WHERE x < 0) AS __scenario_assertion_failures\nLIMIT 10;";

#[test]
fn given_warehouse_run_when_building_artifacts_then_orders_and_terminates_statements() {
    let test_cases = [WarehouseArtifactsTestCase {
        description: "every lifecycle stage, skipping empty and unplanned SQL",
        inputs: WarehouseRuntimeInputs {
            prepare_cleanup: Some(statements(&["DROP TABLE a", "DROP TABLE b;  \n"])),
            fixtures: vec![
                FixtureStatements {
                    kind: "source".to_owned(),
                    logical_name: "raw/orders".to_owned(),
                    statements: statements(&["CREATE TABLE f AS SELECT 1"]),
                },
                FixtureStatements {
                    kind: "source".to_owned(),
                    logical_name: "empty".to_owned(),
                    statements: Vec::new(),
                },
            ],
            seeds: vec![NamedStatements {
                name: "countries".to_owned(),
                statements: statements(&["INSERT INTO c VALUES (1)", "   "]),
            }],
            models: vec![
                NamedStatements {
                    name: "orders".to_owned(),
                    statements: statements(&["CREATE TABLE o AS SELECT 1"]),
                },
                NamedStatements {
                    name: "staging".to_owned(),
                    statements: statements(&["CREATE VIEW s AS SELECT 1"]),
                },
                NamedStatements {
                    name: "unplanned".to_owned(),
                    statements: statements(&["SELECT 1"]),
                },
            ],
            model_entries: vec![
                ModelArtifactEntry {
                    name: "orders".to_owned(),
                    relative_path: PathBuf::from("sql/models/marts/orders.sql"),
                },
                ModelArtifactEntry {
                    name: "staging".to_owned(),
                    relative_path: PathBuf::from("staging.sql"),
                },
            ],
            expectations: expectation_sql(),
            final_cleanup: Some(Vec::new()),
        },
        expected_artifacts: vec![
            (
                PathBuf::from("cleanup/prepare.sql"),
                "DROP TABLE a;\n\nDROP TABLE b;",
            ),
            (
                PathBuf::from("fixtures/source__raw__orders.sql"),
                "CREATE TABLE f AS SELECT 1;",
            ),
            (
                PathBuf::from("sql/seeds/countries.sql"),
                "INSERT INTO c VALUES (1);\n\n   ",
            ),
            (
                PathBuf::from("sql/models/marts/orders.sql"),
                "CREATE TABLE o AS SELECT 1;",
            ),
            (
                PathBuf::from("sql/models/staging.sql"),
                "CREATE VIEW s AS SELECT 1;",
            ),
            (
                PathBuf::from("expectations/expected__order_totals.sql"),
                "SELECT 1 EXCEPT SELECT 2",
            ),
            (
                PathBuf::from("expectations/assertion__no_negative.sql"),
                ASSERTION_SQL,
            ),
        ],
    }];

    for test_case in test_cases {
        assert_eq!(
            artifact_pairs(build_runtime_artifacts(&test_case.inputs)),
            expected_pairs(&test_case.expected_artifacts),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_local_replay_when_building_artifacts_then_writes_loads_functions_and_models() {
    let test_cases = [LocalArtifactsTestCase {
        description: "converted fixtures, functions under their language and model SQL",
        inputs: LocalRuntimeInputs {
            fixtures: vec![FixtureStatements {
                kind: "source".to_owned(),
                logical_name: "raw/orders".to_owned(),
                statements: statements(&[
                    "CREATE TABLE \"__sqb_local__source__raw_orders\" AS SELECT 1 AS id",
                ]),
            }],
            functions: vec![
                FunctionStatements {
                    relative_path: PathBuf::from("sql/functions/sql/add_one.sql"),
                    language: "sql".to_owned(),
                    statements: statements(&["CREATE MACRO add_one(x) AS x + 1"]),
                },
                FunctionStatements {
                    relative_path: PathBuf::from("util/score.py"),
                    language: "python".to_owned(),
                    statements: statements(&["CREATE FUNCTION score()", "SELECT 1;"]),
                },
            ],
            models: vec![(PathBuf::from("orders.sql"), "SELECT 1\n\n".to_owned())],
            expectations: expectation_sql(),
        },
        expected_artifacts: vec![
            (
                PathBuf::from("fixtures/source__raw__orders.sql"),
                "CREATE TABLE \"__sqb_local__source__raw_orders\" AS SELECT 1 AS id;",
            ),
            (
                PathBuf::from("sql/functions/sql/add_one.sql"),
                "CREATE MACRO add_one(x) AS x + 1;",
            ),
            (
                PathBuf::from("sql/functions/python/util/score.sql"),
                "CREATE FUNCTION score();\n\nSELECT 1;",
            ),
            (PathBuf::from("sql/models/orders.sql"), "SELECT 1\n\n"),
            (
                PathBuf::from("expectations/expected__order_totals.sql"),
                "SELECT 1 EXCEPT SELECT 2",
            ),
            (
                PathBuf::from("expectations/assertion__no_negative.sql"),
                ASSERTION_SQL,
            ),
        ],
    }];

    for test_case in test_cases {
        assert_eq!(
            artifact_pairs(build_local_runtime_artifacts(&test_case.inputs)),
            expected_pairs(&test_case.expected_artifacts),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_scenario_result_when_listing_checks_then_each_names_its_outcome_and_rows() {
    let test_cases = [
        ChildRowsTestCase {
            description: "failed checks count what differed; passing ones say nothing",
            row: failing_result_row(),
            expected_rows: vec![
                child("expected", "fact_orders", "FAIL", "3 rows differ"),
                child("expected", "dim_customers", "PASS", ""),
                child("assertion", "no_negative", "FAIL", "1 row"),
                child("assertion", "few", "FAIL", "3 rows"),
                child("assertion", "ok", "PASS", ""),
            ],
        },
        ChildRowsTestCase {
            description: "checks that could not run are errors without counts",
            row: ScenarioResultRow {
                name: "orders_errored".to_owned(),
                status: "FAIL".to_owned(),
                expected: vec![ExpectedRow {
                    model_name: "fact_orders".to_owned(),
                    failed: true,
                    error: coded(Some("X504"), "comparison failed to run", None),
                    ..ExpectedRow::default()
                }],
                assertions: vec![AssertionRow {
                    name: "no_negative".to_owned(),
                    failed: true,
                    error: coded(Some("X507"), "assertion failed to run", None),
                    ..AssertionRow::default()
                }],
                ..ScenarioResultRow::default()
            },
            expected_rows: vec![
                child("expected", "fact_orders", "ERROR", ""),
                child("assertion", "no_negative", "ERROR", ""),
            ],
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            expectation_child_rows(&scenario_steps(&test_case.row)),
            test_case.expected_rows,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_retained_scenarios_when_listing_then_shows_duckdb_under_verbose_and_relations_under_retain()
 {
    let local: ScenarioResultRow = ScenarioResultRow {
        name: "orders_local".to_owned(),
        status: "PASS".to_owned(),
        local: true,
        retained: true,
        local_duckdb_path: Some("target/run/scenarios/orders_local/local.duckdb".to_owned()),
        ..ScenarioResultRow::default()
    };
    let test_cases = [
        RetainedTestCase {
            description: "nothing retained renders nothing",
            rows: vec![ScenarioResultRow::default()],
            flags: (true, false),
            expected_text: "",
        },
        RetainedTestCase {
            description: "--retain lists the warehouse relations",
            rows: vec![failing_result_row(), local.clone()],
            flags: (true, false),
            expected_text: "\nRetained (2):\n  orders_paid\n    source    raw_orders -> main.__sqb_abc__source__raw_orders\n    model     fact_orders -> main.__sqb_abc__model__fact_orders\n  orders_local\n    duckdb    target/run/scenarios/orders_local/local.duckdb\n",
        },
        RetainedTestCase {
            description: "--verbose without --retain lists only the local DuckDB file",
            rows: vec![failing_result_row(), local.clone()],
            flags: (false, true),
            expected_text: "\nRetained (1):\n  orders_local\n    duckdb    target/run/scenarios/orders_local/local.duckdb\n",
        },
        RetainedTestCase {
            description: "neither --retain nor --verbose lists nothing",
            rows: vec![failing_result_row(), local],
            flags: (false, false),
            expected_text: "",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            render_retained_section(&test_case.rows, test_case.flags, PLAIN),
            test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_namespace_when_rendering_header_line_then_names_it_and_its_source() {
    let test_cases = [
        NamespaceLineTestCase {
            description: "a namespaced run names the namespace and where it came from",
            namespace: ScenarioNamespace {
                value: Some("ci_42".to_owned()),
                source: "cli".to_owned(),
            },
            expected_text: "  namespace  ci_42 (from cli)\n",
        },
        NamespaceLineTestCase {
            description: "a run without a namespace prints nothing",
            namespace: ScenarioNamespace {
                value: None,
                source: "unset".to_owned(),
            },
            expected_text: "",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            render_namespace_line(&test_case.namespace, PLAIN),
            test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}
