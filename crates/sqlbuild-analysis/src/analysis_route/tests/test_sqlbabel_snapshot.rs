//! How SQLBuild reads each listed type through SQLBabel: its normalized type and the findings of a
//! cast to it. A SQLBabel bump that changes either shows up here, line by line, before it merges.

use crate::analysis_route::models::{
    AnalysisInput, BigQueryDialect, ClickHouseDialect, DatabricksDialect, DuckDbDialect,
    PostgresDialect, SnowflakeDialect, SqliteDialect, StandInSchema, TsqlDialect,
};
use crate::analysis_route::tests::helpers::orders;
use crate::analysis_route::tests::test_types::SqlbabelSnapshotTestCase;
use crate::analysis_route::types::NativeDialect;
use crate::type_system::main::normalize_type::normalize_type;
use crate::type_system::models::TypeNormalization;

const ACCEPT_VARIABLE: &str = "SQLBUILD_ACCEPT_SQLBABEL_SNAPSHOT";
const NATIVE_DIALECTS: [&dyn NativeDialect; 8] = [
    &BigQueryDialect,
    &ClickHouseDialect,
    &DatabricksDialect,
    &DuckDbDialect,
    &PostgresDialect,
    &SnowflakeDialect,
    &SqliteDialect,
    &TsqlDialect,
];

#[test]
fn given_listed_types_when_reading_them_through_sqlbabel_then_each_line_is_the_accepted_one()
-> Result<(), String> {
    let test_cases = [SqlbabelSnapshotTestCase {
        description: "every listed type in its dialect, normalized and cast",
        types: "src/analysis_route/tests/fixtures/sqlbabel_snapshot_types.tsv",
        accepted: "src/analysis_route/tests/fixtures/sqlbabel_snapshot_accepted.tsv",
        expected_changes: &[],
    }];

    for test_case in test_cases {
        let root: &str = env!("CARGO_MANIFEST_DIR");
        let types: String = std::fs::read_to_string(format!("{root}/{}", test_case.types))
            .map_err(|error| error.to_string())?;
        let found: Vec<String> = types.lines().map(snapshot_line).collect::<Result<_, _>>()?;
        assert!(
            !found.is_empty(),
            "{}: {} lists no types",
            test_case.description,
            test_case.types
        );
        let path: String = format!("{root}/{}", test_case.accepted);
        // Accepting writes the found lines first, so the comparison below then finds no change.
        if std::env::var(ACCEPT_VARIABLE).as_deref() == Ok("1") {
            std::fs::write(&path, found.concat()).map_err(|error| error.to_string())?;
        }
        let accepted: String = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let accepted: Vec<&str> = accepted.split_inclusive('\n').collect();
        let changes: Vec<String> = (0..accepted.len().max(found.len()))
            .flat_map(|index| {
                let before: Option<&str> = accepted.get(index).copied();
                let after: Option<&str> = found.get(index).map(String::as_str);
                (before != after).then(|| {
                    [
                        before.map(|line| format!("-{line}")),
                        after.map(|line| format!("+{line}")),
                    ]
                })
            })
            .flatten()
            .flatten()
            .collect();
        assert_eq!(
            changes,
            test_case.expected_changes,
            "{}: {} lines changed; give each a reason, then accept them with \
             `make accept-sqlbabel-snapshot` and commit the diff of {}:\n{}",
            test_case.description,
            changes.len(),
            test_case.accepted,
            changes.concat()
        );
    }
    Ok(())
}

/// `dialect<TAB>type<TAB>normalized<TAB>cast findings`, for one `dialect<TAB>type` line.
fn snapshot_line(entry: &str) -> Result<String, String> {
    let (dialect, type_sql) = entry
        .split_once('\t')
        .ok_or_else(|| format!("not `dialect<TAB>type`: {entry}"))?;
    let normalized: String = normalize_type(type_sql, dialect)
        .map(|normalization: TypeNormalization| {
            let normalized = &normalization.normalized;
            let read: &str = normalization
                .parse_error
                .as_ref()
                .map_or("parsed", |_| "text fallback");
            format!(
                "{} {} ({read})",
                normalized.normalized_name,
                normalized.family.as_str()
            )
        })
        .map_err(|error| format!("{entry}: {error:?}"))?;
    let cast: String = NATIVE_DIALECTS
        .iter()
        .find(|native| native.name() == dialect)
        .map_or_else(|| "-".to_owned(), |native| cast_findings(*native, type_sql));
    Ok(format!("{dialect}\t{type_sql}\t{normalized}\t{cast}\n"))
}

/// The finding codes of `SELECT CAST(NULL AS type)` over `orders`, `ok` for none, or the gap.
fn cast_findings(dialect: &dyn NativeDialect, type_sql: &str) -> String {
    let sql: String = format!("SELECT CAST(NULL AS {type_sql}) AS v FROM orders");
    let schema: StandInSchema = orders();
    let references: [(String, String, String); 1] = [(
        "orders".to_owned(),
        "model".to_owned(),
        "shop.orders".to_owned(),
    )];
    let analysis = dialect.analyse(&AnalysisInput {
        sql: &sql,
        schema: &schema,
        references: &references,
        extension_functions: &[],
        quoted_ignore_case: false,
    });
    match analysis {
        Ok(analysis) if analysis.diagnostics.is_empty() => "ok".to_owned(),
        Ok(analysis) => analysis
            .diagnostics
            .iter()
            .map(|row| row.code.as_str())
            .collect::<Vec<&str>>()
            .join(" "),
        Err(gap) => format!("gap: {}", gap.construct.replace(['\t', '\n'], " ")),
    }
}
