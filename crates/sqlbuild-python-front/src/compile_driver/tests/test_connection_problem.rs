use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;

use crate::compile_driver::_helpers::model_sinks::connection_problem;
use crate::compile_driver::models::{ConnectionRoles, SourceConnection};
use crate::compile_driver::tests::test_types::ConnectionProblemTestCase;

#[test]
fn given_a_sink_connection_when_checking_it_then_only_target_kinds_pass() {
    let test_cases = [
        ConnectionProblemTestCase {
            description: "a ClickHouse connection passes",
            kind: "clickhouse",
            connection: "serving_conn",
            expected_problem: None,
        },
        ConnectionProblemTestCase {
            description: "an s3 connection passes, as SQLLoad writes files there",
            kind: "s3",
            connection: "serving_conn",
            expected_problem: None,
        },
        ConnectionProblemTestCase {
            description: "a connection of a kind SQLLoad doesn't load into is refused",
            kind: "mysql",
            connection: "serving_conn",
            expected_problem: Some(
                "connection 'serving_conn' is a mysql connection; a sink delivers into \
                 snowflake, databricks, bigquery, clickhouse, duckdb, motherduck, postgres or \
                 writes files to s3, gcs, filesystem",
            ),
        },
        ConnectionProblemTestCase {
            description: "an undefined connection is refused",
            kind: "clickhouse",
            connection: "missing",
            expected_problem: Some(
                "connection 'missing' is not defined; define [connections.missing] with the kind \
                 of its destination, or name another in [targets.prod.sinks.serving]",
            ),
        },
    ];

    for test_case in test_cases {
        let mut connection_settings = toml::Table::new();
        connection_settings.insert("kind".to_owned(), test_case.kind.into());
        let roles = ConnectionRoles {
            sources: vec![SourceConnection {
                name: "serving_conn".to_owned(),
                file: PROJECT_CONFIG_FILENAME,
                settings: connection_settings,
            }],
            warehouses: Vec::new(),
        };
        let mut settings = toml::Table::new();
        settings.insert("connection".to_owned(), test_case.connection.into());

        let problem: Option<String> = connection_problem(&roles, &settings, ("prod", "serving"));

        assert_eq!(
            problem.as_deref(),
            test_case.expected_problem,
            "{}",
            test_case.description
        );
    }
}
