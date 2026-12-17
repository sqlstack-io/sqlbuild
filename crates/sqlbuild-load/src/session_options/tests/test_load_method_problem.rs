use crate::session_options::main::load_method_problem::load_method_problem;
use crate::session_options::tests::test_types::LoadMethodProblemTestCase;

/// The refusal for a warehouse whose SQLLoad session takes no `load_method`.
const NO_LOAD_METHOD: &str = "load_method is only for motherduck and snowflake connections; SQLLoad \
     picks each table's route on postgres itself, and `sqb plan` shows it. Remove load_method";

#[test]
fn given_a_connection_setting_load_method_when_checking_it_then_only_warehouses_whose_sqlload_session_takes_one_accept_it()
 {
    let test_cases = [
        LoadMethodProblemTestCase {
            description: "Snowflake loads from an external stage named by load_method",
            adapter: "snowflake",
            keys: &["account", "load_method"],
            expected_problem: None,
        },
        LoadMethodProblemTestCase {
            description: "MotherDuck takes a local load_method",
            adapter: "motherduck",
            keys: &["load_method"],
            expected_problem: None,
        },
        LoadMethodProblemTestCase {
            description: "a Postgres connection without load_method is fine",
            adapter: "postgres",
            keys: &["host", "dbname"],
            expected_problem: None,
        },
        LoadMethodProblemTestCase {
            description: "SQLBuild loads nothing into SQLite, so it has no route to choose",
            adapter: "sqlite",
            keys: &["load_method"],
            expected_problem: Some(
                "load_method is only for motherduck and snowflake connections; SQLBuild doesn't \
                 load into sqlite. Remove load_method",
            ),
        },
        LoadMethodProblemTestCase {
            description: "Postgres has no load_method to choose",
            adapter: "postgres",
            keys: &["host", "load_method"],
            expected_problem: Some(NO_LOAD_METHOD),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            load_method_problem(test_case.adapter, test_case.keys).as_deref(),
            test_case.expected_problem,
            "{}",
            test_case.description
        );
    }
    for adapter in ["duckdb", "clickhouse", "bigquery", "databricks"] {
        assert!(
            load_method_problem(adapter, &["load_method"])
                .is_some_and(|problem| problem.contains(&format!("route on {adapter} itself"))),
            "{adapter} takes no load_method"
        );
    }
}
