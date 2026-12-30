use std::time::{Duration, Instant};

use crate::file_paths::constants::UNSPLICEABLE_FILE_PATH_CODE;
use crate::file_paths::main::anchor_file_paths::anchor_file_paths;
use crate::file_paths::main::file_path_diagnostics::file_path_diagnostics;
use crate::file_paths::main::file_path_sites::file_path_sites;

const ROOT: &str = "/work/shop";

#[test]
fn given_relative_file_paths_when_anchored_then_each_resolves_under_the_project_root() {
    let cases: &[(&str, &str)] = &[
        (
            "SELECT * FROM read_csv('orders.csv')",
            "SELECT * FROM read_csv('/work/shop/orders.csv')",
        ),
        (
            "select * from READ_PARQUET(['a.parquet', 'data/b.parquet',])",
            "select * from READ_PARQUET(['/work/shop/a.parquet', '/work/shop/data/b.parquet',])",
        ),
        (
            "SELECT * FROM read_csv('o.csv', delim = ',', dateformat = '%Y')",
            "SELECT * FROM read_csv('/work/shop/o.csv', delim = ',', dateformat = '%Y')",
        ),
        (
            "SELECT * FROM 'orders.csv' o JOIN 'data/items.parquet' i USING (id)",
            "SELECT * FROM '/work/shop/orders.csv' o JOIN '/work/shop/data/items.parquet' i USING (id)",
        ),
        (
            "SELECT * FROM /* local */ 'orders.csv'",
            "SELECT * FROM /* local */ '/work/shop/orders.csv'",
        ),
        (
            "WITH o AS (SELECT * FROM 'orders.csv') SELECT * FROM o WHERE id IN (SELECT id FROM '../keep.csv')",
            "WITH o AS (SELECT * FROM '/work/shop/orders.csv') SELECT * FROM o WHERE id IN (SELECT id FROM '/work/shop/../keep.csv')",
        ),
        (
            "COPY (SELECT * FROM t) TO 'exports/t.csv' (FORMAT csv)",
            "COPY (SELECT * FROM t) TO '/work/shop/exports/t.csv' (FORMAT csv)",
        ),
        (
            "COPY t FROM 'in.csv' (HEADER)",
            "COPY t FROM '/work/shop/in.csv' (HEADER)",
        ),
        (
            "ATTACH DATABASE IF NOT EXISTS 'lookup.duckdb' AS lookup (READ_ONLY)",
            "ATTACH DATABASE IF NOT EXISTS '/work/shop/lookup.duckdb' AS lookup (READ_ONLY)",
        ),
        (
            "SELECT * FROM read_csv('o''brien.csv')",
            "SELECT * FROM read_csv('/work/shop/o''brien.csv')",
        ),
        (
            "SELECT 'é' AS a, * FROM 'ü.csv'",
            "SELECT 'é' AS a, * FROM '/work/shop/ü.csv'",
        ),
        (
            "ATTACH 'a.duckdb' AS a; SELECT 'b.duckdb' AS name",
            "ATTACH '/work/shop/a.duckdb' AS a; SELECT 'b.duckdb' AS name",
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(anchor_file_paths(sql, ROOT), *expected, "{sql}");
    }
}

#[test]
fn given_paths_that_resolve_anywhere_or_strings_that_are_not_paths_when_anchored_then_sql_is_unchanged() {
    for sql in [
        "SELECT * FROM read_csv('/data/orders.csv')",
        "SELECT * FROM read_csv('s3://bucket/orders.csv')",
        "SELECT * FROM read_parquet('https://example.com/o.parquet')",
        r"SELECT * FROM read_csv('C:\data\orders.csv')",
        "SELECT * FROM read_csv('~/orders.csv')",
        "ATTACH 'md:shop' AS shop",
        "ATTACH ':memory:' AS scratch",
        "SELECT * FROM read_csv('s3://bucket/' || name)",
        "SELECT EXTRACT(year FROM '2020-01-01'::DATE)",
        "SELECT TRIM(BOTH 'x' FROM 'xyx'), SUBSTRING('abc' FROM 2)",
        "SELECT * FROM t WHERE a IS DISTINCT FROM 'orders.csv'",
        "SELECT * FROM t WHERE name GLOB '*.csv'",
        "SELECT 'read_csv' AS f, 'orders.csv' AS name FROM t",
        "SELECT 1",
    ] {
        assert_eq!(anchor_file_paths(sql, ROOT), sql, "{sql}");
    }
}

#[test]
fn given_a_root_with_a_quote_or_a_trailing_separator_when_anchored_then_the_literal_stays_valid() {
    assert_eq!(
        anchor_file_paths("SELECT * FROM 'o.csv'", "/tmp/it's/"),
        "SELECT * FROM '/tmp/it''s/o.csv'"
    );
    assert_eq!(
        anchor_file_paths("SELECT * FROM 'o.csv'", r"C:\shop\"),
        r"SELECT * FROM 'C:\shop/o.csv'"
    );
}

#[test]
fn given_a_path_built_by_an_expression_when_checked_then_it_is_refused_at_its_range() {
    for (sql, refused) in [
        ("SELECT * FROM read_csv('data/' || name)", "'data/' || name"),
        ("SELECT * FROM read_csv(getvariable('p'))", "getvariable('p')"),
        ("SELECT * FROM read_csv(E'orders.csv')", "E'orders.csv'"),
    ] {
        let rows = file_path_diagnostics("duckdb", sql);
        assert_eq!(rows.len(), 1, "{sql}");
        assert_eq!(rows[0].code, UNSPLICEABLE_FILE_PATH_CODE);
        let chars: Vec<char> = sql.chars().collect();
        let range: String = chars[rows[0].start.unwrap()..rows[0].end.unwrap()]
            .iter()
            .collect();
        assert_eq!(range, refused, "{sql}");
        assert_eq!(anchor_file_paths(sql, ROOT), sql, "{sql}");
    }
    assert!(file_path_diagnostics("duckdb", "SELECT * FROM read_csv('orders.csv')").is_empty());
}

#[test]
fn given_another_dialect_when_scanned_then_no_site_is_reported() {
    assert!(file_path_sites("postgres", "COPY t FROM 'in.csv'").is_empty());
    assert!(!file_path_sites("motherduck", "SELECT * FROM 'in.csv'").is_empty());
}

#[test]
fn given_wide_many_or_deeply_nested_statements_when_anchored_then_work_stays_linear() {
    let wide: String = format!(
        "SELECT {} FROM read_csv('orders.csv')",
        (0..20_000)
            .map(|index| format!("'v{index}' AS c{index}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let many_files: String = (0..5_000)
        .map(|index| format!("SELECT * FROM read_csv('part_{index}.csv')"))
        .collect::<Vec<_>>()
        .join(" UNION ALL ");
    let nested: String = format!(
        "SELECT * FROM {}'orders.csv'{}",
        "glob(".repeat(5_000),
        ")".repeat(5_000)
    );
    let started = Instant::now();
    assert!(anchor_file_paths(&wide, ROOT).starts_with("SELECT 'v0'"));
    assert_eq!(
        anchor_file_paths(&many_files, ROOT).matches("'/work/shop/part_").count(),
        5_000
    );
    assert!(anchor_file_paths(&nested, ROOT).contains("'/work/shop/orders.csv'"));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );

    // Half the statements hold a word that sends them to the token scan.
    let plain: Vec<String> = (0..20_000)
        .map(|index| match index % 2 {
            0 => format!("INSERT INTO orders SELECT * FROM staging WHERE status = 's{index}'"),
            _ => format!("INSERT INTO orders SELECT * FROM staging WHERE note = 'copy {index}'"),
        })
        .collect();
    let started = Instant::now();
    assert!(plain.iter().all(|sql| anchor_file_paths(sql, ROOT) == sql.as_str()));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "statements without a file path took {:?}",
        started.elapsed()
    );
}
