use crate::semantic_validation::main::diagnostics::binding_diagnostics;
use crate::semantic_validation::main::located_type_spans::located_type_spans;
use crate::semantic_validation::models::DiagnosticRow;
use crate::semantic_validation::tests::test_types::TypeLocationTestCase;
use crate::semantic_validation::types::SpannedFinding;

#[test]
fn given_position_less_type_findings_when_mapping_then_each_points_at_its_own_expression()
-> Result<(), String> {
    let test_cases = [
        TypeLocationTestCase {
            description: "two literal casts land on their own casts",
            sql: "SELECT CAST(TIMESTAMP '2026-04-01' AS INTEGER) AS a, \
                  CAST(TIMESTAMP '2026-04-02' AS INTEGER) AS b FROM orders",
            dialect: "duckdb",
            findings: &[
                ("W213", "Cannot cast timestamp to integer"),
                ("W213", "Cannot cast timestamp to integer"),
            ],
            expected_starts: &["CAST(TIMESTAMP '2026-04-01'", "CAST(TIMESTAMP '2026-04-02'"],
        },
        TypeLocationTestCase {
            description: "a literal cast skips an unrelated cast to the same type",
            sql: "SELECT CAST(1 AS INTEGER) AS a UNION ALL \
                  SELECT CAST(TIMESTAMP '2026-01-01' AS INTEGER)",
            dialect: "duckdb",
            findings: &[("E218", "Cannot cast timestamp to integer")],
            expected_starts: &["CAST(TIMESTAMP"],
        },
        TypeLocationTestCase {
            description: "set-operation findings point at the branch projection",
            sql: "SELECT 1 AS order_id, 'open' AS status UNION ALL SELECT 'x', 'closed' \
                  UNION ALL SELECT 'y', 'void'",
            dialect: "snowflake",
            findings: &[
                (
                    "W214",
                    "Set-operation column 1 may fail during runtime conversion: \
                     accumulated type NUMBER, next type VARCHAR",
                ),
                (
                    "W214",
                    "Set-operation column 1 may fail during runtime conversion: \
                     accumulated type NUMBER, next type VARCHAR",
                ),
            ],
            expected_starts: &["'x'", "'y'"],
        },
        TypeLocationTestCase {
            description: "coercible-literal comparisons land on their own literals",
            sql: "SELECT 1 = 'not-a-number' AS first_result, 2 = 'not-a-number' AS second_result",
            dialect: "duckdb",
            findings: &[
                ("W213", "Comparison contains an invalid coercible literal"),
                ("W213", "Comparison contains an invalid coercible literal"),
            ],
            expected_starts: &["'not-a-number' AS first", "'not-a-number' AS second"],
        },
        TypeLocationTestCase {
            description: "a set-operation arity finding points at the operator",
            sql: "SELECT 1 AS a, 2 AS b EXCEPT SELECT 1",
            dialect: "duckdb",
            findings: &[(
                "E216",
                "Set-operation operands return different column counts: left 2, right 1",
            )],
            expected_starts: &["EXCEPT"],
        },
    ];
    for test_case in &test_cases {
        let rows = test_case
            .findings
            .iter()
            .map(|(code, message)| DiagnosticRow {
                code: (*code).to_owned(),
                message: (*message).to_owned(),
                line: None,
                column: None,
                start: None,
                end: None,
                severity: "error".to_owned(),
            })
            .collect();
        let mapped = binding_diagnostics(test_case.sql, test_case.dialect, rows)?;
        let observed: Vec<String> = mapped
            .iter()
            .zip(test_case.expected_starts)
            .map(|(row, expected)| {
                row.start.map_or_else(String::new, |start| {
                    test_case
                        .sql
                        .chars()
                        .skip(start)
                        .take(expected.chars().count())
                        .collect()
                })
            })
            .collect();
        assert_eq!(
            mapped.len(),
            test_case.expected_starts.len(),
            "{}",
            test_case.description
        );
        assert_eq!(
            observed, test_case.expected_starts,
            "{}",
            test_case.description
        );
        assert!(
            mapped
                .iter()
                .all(|row| row.line.is_some() && row.column.is_some()),
            "{}",
            test_case.description
        );
    }
    Ok(())
}

#[test]
fn given_each_native_dialect_when_placing_type_findings_then_spans_follow_its_own_tokens() {
    const SET_OPERATION: (&str, &str) = (
        "W214",
        "Set-operation column 2 may fail during runtime conversion: \
         accumulated type INTEGER, next type VARCHAR",
    );
    const CAST: (&str, &str) = ("E218", "Cannot cast varchar to integer");
    let test_cases = [
        TypeLocationTestCase {
            description: "DuckDB's :: cast after a non-ASCII literal, counted in characters",
            sql: "SELECT 'Été' AS label, status::INTEGER AS code FROM orders",
            dialect: "duckdb",
            findings: &[CAST],
            expected_starts: &["status::INTEGER"],
        },
        TypeLocationTestCase {
            description: "PostgreSQL's :: cast",
            sql: "SELECT 'Été' AS label, status::INTEGER AS code FROM orders",
            dialect: "postgresql",
            findings: &[CAST],
            expected_starts: &["status::INTEGER"],
        },
        TypeLocationTestCase {
            description: "SQLite's CAST",
            sql: "SELECT 'Été' AS label, CAST(status AS INTEGER) AS code FROM orders",
            dialect: "sqlite",
            findings: &[CAST],
            expected_starts: &["CAST(status"],
        },
        TypeLocationTestCase {
            description: "Snowflake's TRY_CAST",
            sql: "SELECT 'Été' AS label, TRY_CAST(status AS INTEGER) AS code FROM orders",
            dialect: "snowflake",
            findings: &[CAST],
            expected_starts: &["TRY_CAST(status"],
        },
        TypeLocationTestCase {
            description: "BigQuery's SAFE_CAST",
            sql: "SELECT 'Été' AS label, SAFE_CAST(status AS INT64) AS code FROM orders",
            dialect: "bigquery",
            findings: &[("E218", "Cannot cast string to int64")],
            expected_starts: &["SAFE_CAST(status"],
        },
        TypeLocationTestCase {
            description: "Databricks' try_cast",
            sql: "SELECT 'Été' AS label, try_cast(status AS INT) AS code FROM orders",
            dialect: "databricks",
            findings: &[("E218", "Cannot cast string to integer")],
            expected_starts: &["try_cast(status"],
        },
        TypeLocationTestCase {
            description: "ClickHouse's CAST",
            sql: "SELECT 'Été' AS label, CAST(status AS Int32) AS code FROM orders",
            dialect: "clickhouse",
            findings: &[("E218", "Cannot cast string to integer")],
            expected_starts: &["CAST(status"],
        },
        TypeLocationTestCase {
            description: "SQL Server's TRY_CAST",
            sql: "SELECT N'Été' AS label, TRY_CAST(status AS INT) AS code FROM orders",
            dialect: "tsql",
            findings: &[("E218", "Cannot cast varchar to integer")],
            expected_starts: &["TRY_CAST(status"],
        },
        TypeLocationTestCase {
            description: "a set-operation column on SQL Server, whose QUALIFY is a name",
            sql: "SELECT 1 AS qualify, 2 AS b UNION ALL SELECT 3, 'x'",
            dialect: "tsql",
            findings: &[SET_OPERATION],
            expected_starts: &["'x'"],
        },
        TypeLocationTestCase {
            description: "a set-operation column on ClickHouse",
            sql: "SELECT 1 AS a, 2 AS b UNION ALL SELECT 3, 'x'",
            dialect: "clickhouse",
            findings: &[SET_OPERATION],
            expected_starts: &["'x'"],
        },
    ];
    for test_case in &test_cases {
        let findings: Vec<SpannedFinding<'_>> = test_case
            .findings
            .iter()
            .map(|(code, message)| (*code, *message, None))
            .collect();
        let spans = located_type_spans(test_case.sql, test_case.dialect, &findings);
        let observed: Vec<String> = spans
            .iter()
            .zip(test_case.expected_starts)
            .map(|(span, expected)| {
                span.map_or_else(String::new, |(start, _)| {
                    test_case
                        .sql
                        .chars()
                        .skip(start)
                        .take(expected.chars().count())
                        .collect()
                })
            })
            .collect();
        assert_eq!(
            observed, test_case.expected_starts,
            "{}",
            test_case.description
        );
    }
}
