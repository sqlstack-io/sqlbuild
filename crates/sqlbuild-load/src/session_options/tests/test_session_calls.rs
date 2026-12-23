use crate::session_options::main::session_calls::session_calls;
use crate::session_options::tests::test_types::SessionCallsTestCase;

/// What each warehouse's session must do for the pinned SQLLoad. SQLBuild's load session implements all of these; when a SQLLoad bump changes one, check `LoadSession` handles the new call on that warehouse before updating it here.
#[test]
fn given_each_warehouse_when_reading_the_calls_its_session_needs_then_the_pinned_sqlload_names_them()
 {
    let test_cases = [
        SessionCallsTestCase {
            description: "Postgres copies rows in",
            adapter: "postgres",
            expected_calls: &["copy_in"],
        },
        SessionCallsTestCase {
            description: "ClickHouse copies rows in, and writes files' rows in place",
            adapter: "clickhouse",
            expected_calls: &["copy_in", "write_rows"],
        },
        SessionCallsTestCase {
            description: "DuckDB needs bound statements only to read files in place",
            adapter: "duckdb",
            expected_calls: &["execute_bound"],
        },
        SessionCallsTestCase {
            description: "MotherDuck needs the same as DuckDB",
            adapter: "motherduck",
            expected_calls: &["execute_bound"],
        },
        SessionCallsTestCase {
            description: "BigQuery loads Parquet, calls its API, and reads query results as Arrow",
            adapter: "bigquery",
            expected_calls: &["load_parquet", "bigquery_api", "query_arrow"],
        },
        SessionCallsTestCase {
            description: "Snowflake reads query results by column name and downloads stage files",
            adapter: "snowflake",
            expected_calls: &["query_named", "stage_files"],
        },
        SessionCallsTestCase {
            description: "Databricks also puts and removes files in its volume, reads query \
                          results as Arrow, and removes emptied staging folders",
            adapter: "databricks",
            expected_calls: &[
                "query_named",
                "volume_files",
                "query_arrow",
                "remove_volume_directory",
            ],
        },
        SessionCallsTestCase {
            description: "an adapter SQLLoad has no session for needs none",
            adapter: "trino",
            expected_calls: &[],
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            session_calls(test_case.adapter),
            test_case.expected_calls,
            "{}",
            test_case.description
        );
    }
}
