use std::path::{Path, PathBuf};

use crate::lint_text::errors::LintTextError;
use crate::lint_text::main::format_sql_bodies::format_sql_bodies;
use crate::lint_text::models::FormatFile;
use crate::lint_text::tests::helpers::repository_projects;
use crate::lint_text::tests::test_types::FormatIdempotenceTestCase;

#[test]
fn given_every_repository_project_when_formatting_twice_then_no_dialect_changes_the_second_pass()
-> Result<(), LintTextError> {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let projects: Vec<(PathBuf, Vec<FormatFile>)> = repository_projects(&root);
    let test_cases = [
        FormatIdempotenceTestCase {
            description: "formatting as DuckDB settles in one pass",
            dialect: "duckdb",
            expected_second_pass_changes: Vec::new(),
        },
        FormatIdempotenceTestCase {
            description: "formatting as Snowflake settles in one pass",
            dialect: "snowflake",
            expected_second_pass_changes: Vec::new(),
        },
        FormatIdempotenceTestCase {
            description: "formatting as Databricks settles in one pass",
            dialect: "databricks",
            expected_second_pass_changes: Vec::new(),
        },
        FormatIdempotenceTestCase {
            description: "formatting as BigQuery settles in one pass",
            dialect: "bigquery",
            expected_second_pass_changes: Vec::new(),
        },
        FormatIdempotenceTestCase {
            description: "formatting as PostgreSQL settles in one pass",
            dialect: "postgres",
            expected_second_pass_changes: Vec::new(),
        },
        FormatIdempotenceTestCase {
            description: "formatting as SQL Server settles in one pass",
            dialect: "tsql",
            expected_second_pass_changes: Vec::new(),
        },
    ];
    assert!(
        projects.iter().any(|(project, files)| {
            project.ends_with("benchmarks/duckshop/project") && !files.is_empty()
        }),
        "the corpus holds DuckShop"
    );

    for test_case in test_cases {
        for (project, files) in &projects {
            let once = format_sql_bodies(files, test_case.dialect, 100)?;
            let formatted: Vec<FormatFile> = once
                .formatted
                .into_iter()
                .map(|(index, contents)| FormatFile {
                    relative_parts: files[index].relative_parts.clone(),
                    contents,
                })
                .collect();
            let twice = format_sql_bodies(&formatted, test_case.dialect, 100)?;
            let changed: Vec<String> = twice
                .formatted
                .iter()
                .map(|(index, _)| {
                    formatted[*index]
                        .relative_parts
                        .as_deref()
                        .unwrap_or_default()
                        .join("/")
                })
                .collect();

            assert_eq!(
                changed,
                test_case.expected_second_pass_changes,
                "{} in {}",
                test_case.description,
                project.display()
            );
        }
    }
    Ok(())
}
