//! DuckDB SQL has the project root written in front of each relative file path, refuses paths built by expressions, leaves every other string alone, and anchors in linear time.

use std::time::{Duration, Instant};

use crate::file_paths::_helpers::diagnostics::file_path_diagnostics;
use crate::file_paths::main::anchor_file_paths::anchor_file_paths;
use crate::file_paths::main::file_path_sites::file_path_sites;
use crate::file_paths::tests::helpers::fastest_anchoring;
use crate::file_paths::tests::test_types::{
    AnchorScalingTestCase, AnchorTestCase, AnchorWorkTestCase, DialectSitesTestCase,
    RefusalTestCase,
};

const ROOT: &str = "/work/shop";

#[test]
fn given_relative_file_paths_when_anchored_then_each_resolves_under_the_project_root() {
    let test_cases = [
        AnchorTestCase {
            description: "a read_csv path",
            sql: "SELECT * FROM read_csv('orders.csv')",
            root: "/work/shop",
            expected_sql: "SELECT * FROM read_csv('/work/shop/orders.csv')",
        },
        AnchorTestCase {
            description: "each path of a list, with a trailing comma and any case",
            sql: "select * from READ_PARQUET(['a.parquet', 'data/b.parquet',])",
            root: "/work/shop",
            expected_sql: "select * from READ_PARQUET(['/work/shop/a.parquet', '/work/shop/data/b.parquet',])",
        },
        AnchorTestCase {
            description: "only the first argument, not other string options",
            sql: "SELECT * FROM read_csv('o.csv', delim = ',', dateformat = '%Y')",
            root: "/work/shop",
            expected_sql: "SELECT * FROM read_csv('/work/shop/o.csv', delim = ',', dateformat = '%Y')",
        },
        AnchorTestCase {
            description: "quoted file scans after FROM and JOIN",
            sql: "SELECT * FROM 'orders.csv' o JOIN 'data/items.parquet' i USING (id)",
            root: "/work/shop",
            expected_sql: "SELECT * FROM '/work/shop/orders.csv' o JOIN '/work/shop/data/items.parquet' i USING (id)",
        },
        AnchorTestCase {
            description: "a scan after a comment",
            sql: "SELECT * FROM /* local */ 'orders.csv'",
            root: "/work/shop",
            expected_sql: "SELECT * FROM /* local */ '/work/shop/orders.csv'",
        },
        AnchorTestCase {
            description: "scans in a CTE and a subquery",
            sql: "WITH o AS (SELECT * FROM 'orders.csv') SELECT * FROM o WHERE id IN (SELECT id FROM '../keep.csv')",
            root: "/work/shop",
            expected_sql: "WITH o AS (SELECT * FROM '/work/shop/orders.csv') SELECT * FROM o WHERE id IN (SELECT id FROM '/work/shop/../keep.csv')",
        },
        AnchorTestCase {
            description: "a COPY target after a query",
            sql: "COPY (SELECT * FROM t) TO 'exports/t.csv' (FORMAT csv)",
            root: "/work/shop",
            expected_sql: "COPY (SELECT * FROM t) TO '/work/shop/exports/t.csv' (FORMAT csv)",
        },
        AnchorTestCase {
            description: "a COPY source",
            sql: "COPY t FROM 'in.csv' (HEADER)",
            root: "/work/shop",
            expected_sql: "COPY t FROM '/work/shop/in.csv' (HEADER)",
        },
        AnchorTestCase {
            description: "an ATTACH path after its options",
            sql: "ATTACH DATABASE IF NOT EXISTS 'lookup.duckdb' AS lookup (READ_ONLY)",
            root: "/work/shop",
            expected_sql: "ATTACH DATABASE IF NOT EXISTS '/work/shop/lookup.duckdb' AS lookup (READ_ONLY)",
        },
        AnchorTestCase {
            description: "ATTACH files of the file database types, and a glob call after a comma",
            sql: "ATTACH 'lookup.db' AS l (TYPE sqlite); ATTACH 'more.duckdb' AS m (TYPE DUCKDB); SELECT 1, * FROM glob('data/*.csv')",
            root: "/work/shop",
            expected_sql: "ATTACH '/work/shop/lookup.db' AS l (TYPE sqlite); ATTACH '/work/shop/more.duckdb' AS m (TYPE DUCKDB); SELECT 1, * FROM glob('/work/shop/data/*.csv')",
        },
        AnchorTestCase {
            description: "a path with an escaped quote",
            sql: "SELECT * FROM read_csv('o''brien.csv')",
            root: "/work/shop",
            expected_sql: "SELECT * FROM read_csv('/work/shop/o''brien.csv')",
        },
        AnchorTestCase {
            description: "a path after multibyte text",
            sql: "SELECT 'é' AS a, * FROM 'ü.csv'",
            root: "/work/shop",
            expected_sql: "SELECT 'é' AS a, * FROM '/work/shop/ü.csv'",
        },
        AnchorTestCase {
            description: "an ATTACH path, but not a string in the next statement",
            sql: "ATTACH 'a.duckdb' AS a; SELECT 'b.duckdb' AS name",
            root: "/work/shop",
            expected_sql: "ATTACH '/work/shop/a.duckdb' AS a; SELECT 'b.duckdb' AS name",
        },
        AnchorTestCase {
            description: "a root with a quote",
            sql: "SELECT * FROM 'o.csv'",
            root: "/tmp/it's/",
            expected_sql: "SELECT * FROM '/tmp/it''s/o.csv'",
        },
        AnchorTestCase {
            description: "a root with a trailing backslash",
            sql: "SELECT * FROM 'o.csv'",
            root: r"C:\shop\",
            expected_sql: r"SELECT * FROM 'C:\shop/o.csv'",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            anchor_file_paths(test_case.sql, test_case.root),
            test_case.expected_sql,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_paths_that_resolve_anywhere_or_strings_that_are_not_paths_when_anchored_then_sql_is_unchanged()
 {
    let test_cases = [
        AnchorTestCase {
            description: "an absolute path",
            sql: "SELECT * FROM read_csv('/data/orders.csv')",
            root: "/work/shop",
            expected_sql: "SELECT * FROM read_csv('/data/orders.csv')",
        },
        AnchorTestCase {
            description: "an S3 URL",
            sql: "SELECT * FROM read_csv('s3://bucket/orders.csv')",
            root: "/work/shop",
            expected_sql: "SELECT * FROM read_csv('s3://bucket/orders.csv')",
        },
        AnchorTestCase {
            description: "an HTTPS URL",
            sql: "SELECT * FROM read_parquet('https://example.com/o.parquet')",
            root: "/work/shop",
            expected_sql: "SELECT * FROM read_parquet('https://example.com/o.parquet')",
        },
        AnchorTestCase {
            description: "a Windows drive path",
            sql: r"SELECT * FROM read_csv('C:\data\orders.csv')",
            root: "/work/shop",
            expected_sql: r"SELECT * FROM read_csv('C:\data\orders.csv')",
        },
        AnchorTestCase {
            description: "a home path",
            sql: "SELECT * FROM read_csv('~/orders.csv')",
            root: "/work/shop",
            expected_sql: "SELECT * FROM read_csv('~/orders.csv')",
        },
        AnchorTestCase {
            description: "a MotherDuck database",
            sql: "ATTACH 'md:shop' AS shop",
            root: "/work/shop",
            expected_sql: "ATTACH 'md:shop' AS shop",
        },
        AnchorTestCase {
            description: "an in-memory database",
            sql: "ATTACH ':memory:' AS scratch",
            root: "/work/shop",
            expected_sql: "ATTACH ':memory:' AS scratch",
        },
        AnchorTestCase {
            description: "an expression from a URL",
            sql: "SELECT * FROM read_csv('s3://bucket/' || name)",
            root: "/work/shop",
            expected_sql: "SELECT * FROM read_csv('s3://bucket/' || name)",
        },
        AnchorTestCase {
            description: "FROM inside EXTRACT",
            sql: "SELECT EXTRACT(year FROM '2020-01-01'::DATE)",
            root: "/work/shop",
            expected_sql: "SELECT EXTRACT(year FROM '2020-01-01'::DATE)",
        },
        AnchorTestCase {
            description: "FROM inside TRIM and SUBSTRING",
            sql: "SELECT TRIM(BOTH 'x' FROM 'xyx'), SUBSTRING('abc' FROM 2)",
            root: "/work/shop",
            expected_sql: "SELECT TRIM(BOTH 'x' FROM 'xyx'), SUBSTRING('abc' FROM 2)",
        },
        AnchorTestCase {
            description: "IS DISTINCT FROM",
            sql: "SELECT * FROM t WHERE a IS DISTINCT FROM 'orders.csv'",
            root: "/work/shop",
            expected_sql: "SELECT * FROM t WHERE a IS DISTINCT FROM 'orders.csv'",
        },
        AnchorTestCase {
            description: "the GLOB operator",
            sql: "SELECT * FROM t WHERE name GLOB '*.csv'",
            root: "/work/shop",
            expected_sql: "SELECT * FROM t WHERE name GLOB '*.csv'",
        },
        AnchorTestCase {
            description: "the GLOB operator with a bracketed pattern",
            sql: "SELECT * FROM t WHERE name GLOB ('*.csv')",
            root: "/work/shop",
            expected_sql: "SELECT * FROM t WHERE name GLOB ('*.csv')",
        },
        AnchorTestCase {
            description: "ATTACH connection strings of other database types",
            sql: "ATTACH 'dbname=shop host=localhost' AS pg (TYPE postgres, READ_ONLY); ATTACH 'host=localhost database=shop' AS m (TYPE 'mysql'); ATTACH 'my_warehouse' AS ice (TYPE iceberg)",
            root: "/work/shop",
            expected_sql: "ATTACH 'dbname=shop host=localhost' AS pg (TYPE postgres, READ_ONLY); ATTACH 'host=localhost database=shop' AS m (TYPE 'mysql'); ATTACH 'my_warehouse' AS ice (TYPE iceberg)",
        },
        AnchorTestCase {
            description: "strings that only look like files",
            sql: "SELECT 'read_csv' AS f, 'orders.csv' AS name FROM t",
            root: "/work/shop",
            expected_sql: "SELECT 'read_csv' AS f, 'orders.csv' AS name FROM t",
        },
        AnchorTestCase {
            description: "SQL with no string",
            sql: "SELECT 1",
            root: "/work/shop",
            expected_sql: "SELECT 1",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            anchor_file_paths(test_case.sql, test_case.root),
            test_case.expected_sql,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_path_built_by_an_expression_when_checked_then_it_is_refused_at_its_range() {
    let test_cases = [
        RefusalTestCase {
            description: "a relative path joined to a column",
            sql: "SELECT * FROM read_csv('data/' || name)",
            expected_refused: Some("'data/' || name"),
            expected_rewritten: false,
        },
        RefusalTestCase {
            description: "a relative path joined with a slash between its parts",
            sql: "SELECT * FROM read_csv('data/' || dir || '/' || name)",
            expected_refused: Some("'data/' || dir || '/' || name"),
            expected_rewritten: false,
        },
        RefusalTestCase {
            description: "a path read from a variable",
            sql: "SELECT * FROM read_csv(getvariable('p'))",
            expected_refused: Some("getvariable('p')"),
            expected_rewritten: false,
        },
        RefusalTestCase {
            description: "an escape string",
            sql: "SELECT * FROM read_csv(E'orders.csv')",
            expected_refused: Some("E'orders.csv'"),
            expected_rewritten: false,
        },
        RefusalTestCase {
            description: "a plain relative path is anchored, not refused",
            sql: "SELECT * FROM read_csv('orders.csv')",
            expected_refused: None,
            expected_rewritten: true,
        },
        RefusalTestCase {
            description: "URLs and absolute paths built by expressions resolve anywhere",
            sql: "SELECT * FROM read_parquet(format('s3://bucket/{}.parquet', name)), read_json(concat('https://example.com/', name)), read_csv(name || '/srv/data.csv')",
            expected_refused: None,
            expected_rewritten: false,
        },
    ];
    for test_case in test_cases {
        let chars: Vec<char> = test_case.sql.chars().collect();
        let refused: Vec<String> = file_path_diagnostics("duckdb", test_case.sql)
            .iter()
            .map(|row| {
                let start: usize = row.start.expect("a refusal has a start");
                let end: usize = row.end.expect("a refusal has an end");
                format!(
                    "{}: {}",
                    row.code,
                    chars[start..end].iter().collect::<String>()
                )
            })
            .collect();
        let expected: Vec<String> = test_case
            .expected_refused
            .map(|text| format!("P030: {text}"))
            .into_iter()
            .collect();
        assert_eq!(refused, expected, "{}", test_case.description);
        assert_eq!(
            anchor_file_paths(test_case.sql, ROOT) != test_case.sql,
            test_case.expected_rewritten,
            "{}: only a spliceable path is rewritten",
            test_case.description
        );
    }
}

#[test]
fn given_another_dialect_when_scanned_then_no_site_is_reported() {
    let test_cases = [
        DialectSitesTestCase {
            description: "PostgreSQL reads COPY files on its server",
            dialect: "postgres",
            sql: "COPY t FROM 'in.csv'",
            expected_sites: 0,
        },
        DialectSitesTestCase {
            description: "MotherDuck reads local files where sqb runs",
            dialect: "motherduck",
            sql: "SELECT * FROM 'in.csv'",
            expected_sites: 1,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            file_path_sites(test_case.dialect, test_case.sql).len(),
            test_case.expected_sites,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_wide_many_or_deeply_nested_statements_when_anchored_then_work_stays_linear() {
    let test_cases = [
        AnchorWorkTestCase {
            description: "one statement with 20,000 string columns and one file",
            statements: vec![format!(
                "SELECT {} FROM read_csv('orders.csv')",
                (0..20_000)
                    .map(|index| format!("'v{index}' AS c{index}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )],
            expected_anchored_paths: 1,
            expected_at_most: Duration::from_secs(2),
        },
        AnchorWorkTestCase {
            description: "one statement reading 5,000 files",
            statements: vec![
                (0..5_000)
                    .map(|index| format!("SELECT * FROM read_csv('part_{index}.csv')"))
                    .collect::<Vec<_>>()
                    .join(" UNION ALL "),
            ],
            expected_anchored_paths: 5_000,
            expected_at_most: Duration::from_secs(2),
        },
        AnchorWorkTestCase {
            description: "a file 5,000 calls deep",
            statements: vec![format!(
                "SELECT * FROM {}'orders.csv'{}",
                "glob(".repeat(5_000),
                ")".repeat(5_000)
            )],
            expected_anchored_paths: 1,
            expected_at_most: Duration::from_secs(2),
        },
        AnchorWorkTestCase {
            description: "20,000 statements without a file path, half holding a word that sends them to the token scan",
            statements: (0..20_000)
                .map(|index| {
                    let word: &str = ["status", "copy"][index % 2];
                    format!(
                        "INSERT INTO orders SELECT * FROM staging WHERE note = '{word} {index}'"
                    )
                })
                .collect(),
            expected_anchored_paths: 0,
            expected_at_most: Duration::from_secs(2),
        },
    ];
    for test_case in test_cases {
        let started: Instant = Instant::now();
        let anchored: usize = test_case
            .statements
            .iter()
            .map(|sql| anchor_file_paths(sql, ROOT).matches("'/work/shop/").count())
            .sum();
        let took: Duration = started.elapsed();
        assert_eq!(
            anchored, test_case.expected_anchored_paths,
            "{}",
            test_case.description
        );
        assert!(
            took <= test_case.expected_at_most,
            "{}: took {took:?}",
            test_case.description
        );
    }
}

#[test]
fn given_file_calls_nested_four_times_deeper_when_anchored_then_time_grows_about_fourfold() {
    let test_cases = [
        AnchorScalingTestCase {
            description: "glob calls nested in glob calls",
            function: "glob",
            depth: 5_000,
            expected_at_most_ratio: 8.0,
        },
        AnchorScalingTestCase {
            description: "read_csv calls nested in read_csv calls",
            function: "read_csv",
            depth: 5_000,
            expected_at_most_ratio: 8.0,
        },
    ];
    for test_case in test_cases {
        let nested = |depth: usize| {
            format!(
                "SELECT * FROM {}'orders.csv'{}",
                format!("{}(", test_case.function).repeat(depth),
                ")".repeat(depth)
            )
        };
        let shallow: Duration = fastest_anchoring(&nested(test_case.depth));
        let deep: Duration = fastest_anchoring(&nested(test_case.depth * 4));
        let ratio: f64 = deep.as_secs_f64() / shallow.as_secs_f64().max(f64::EPSILON);
        assert!(
            ratio <= test_case.expected_at_most_ratio,
            "{}: {shallow:?} at depth {}, {deep:?} at four times that ({ratio:.1}x)",
            test_case.description,
            test_case.depth
        );
    }
}
