//! A SQL unit test's mock for a seed it doesn't mock: the seed's CSV, typed as `sqb seed` loads it.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use sqlbuild_discovery::project_validation::errors::SeedCsvRecordsError;
use sqlbuild_discovery::project_validation::main::seed_csv_records::seed_csv_records;
use sqlbuild_discovery::project_validation::models::CsvSettings;
use sqlbuild_sqltext::sql_scan::models::LexicalSyntax;

use crate::compiler::_helpers::sql_tests::markers::marker_names;
use crate::compiler::_helpers::sql_tests::planning::SqlTestPatterns;
use crate::compiler::models::{SqlTestPlanSeed, SqlTestPlanWarning};

/// The largest seed file a test reads as its mock; a larger seed must be mocked in the test.
pub(crate) const MAX_SEED_FILE_MOCK_BYTES: u64 = 256 * 1024;
/// The most rows a test reads from a seed file; each row is one `SELECT` the warehouse plans.
pub(crate) const MAX_SEED_FILE_MOCK_ROWS: usize = 1000;
/// The SQL analysis dialect whose text literals need an `N` prefix to keep Unicode.
const NATIONAL_LITERAL_DIALECT: &str = "tsql";
const UTF8_ENCODINGS: &[&str] = &["utf-8", "utf8", "utf_8"];
/// The quote of a SQL string literal, which a dialect may escape with a backslash.
const STRING_QUOTE: &str = "'";

/// How the dialect spells a text literal.
#[derive(Clone, Copy)]
struct LiteralStyle {
    /// Whether `'...'` strings read a backslash as an escape.
    backslash_escapes: bool,
    /// Whether a literal takes an `N` prefix so it keeps characters outside the code page.
    national: bool,
}

/// Each project seed's file mock, rendered once per planning batch when a test first needs it.
pub(crate) struct SeedFileMocks {
    style: LiteralStyle,
    seeds: HashMap<String, (SqlTestPlanSeed, OnceLock<Result<String, String>>)>,
}

/// One test's seed reads: its name, each chain model's SQL, and the seeds it mocks itself.
pub(crate) struct SeedFileRequest<'a> {
    pub(crate) test_name: &'a str,
    pub(crate) chain: Vec<(&'a str, &'a str)>,
    pub(crate) mocked: &'a BTreeMap<String, String>,
    pub(crate) patterns: &'a SqlTestPatterns,
}

/// The file mocks for a test's unmocked seeds, and an error per seed whose file can't be one.
#[derive(Default)]
pub(crate) struct TestSeedFileMocks {
    pub(crate) mocks: BTreeMap<String, String>,
    pub(crate) failures: Vec<(String, SqlTestPlanWarning)>,
}

impl SeedFileMocks {
    pub(crate) fn new(
        seeds: Vec<SqlTestPlanSeed>,
        lexical: &LexicalSyntax,
        dialect: Option<&str>,
    ) -> Self {
        Self {
            style: LiteralStyle {
                backslash_escapes: lexical
                    .backslash_escape_quotes
                    .iter()
                    .any(|quote| quote == STRING_QUOTE),
                national: dialect == Some(NATIONAL_LITERAL_DIALECT),
            },
            seeds: seeds
                .into_iter()
                .map(|seed| (seed.name.clone(), (seed, OnceLock::new())))
                .collect(),
        }
    }

    /// Seed `name`'s mock SQL from its file, or why it can't be one; `None` for no such seed.
    pub(crate) fn mock_sql(&self, name: &str) -> Option<Result<String, String>> {
        let (seed, rendered) = self.seeds.get(name)?;
        Some(rendered.get_or_init(|| render(seed, self.style)).clone())
    }

    /// The file mocks for each seed the chain reads and the test doesn't mock, first failure each.
    pub(crate) fn for_test(&self, request: SeedFileRequest<'_>) -> TestSeedFileMocks {
        let mut found: TestSeedFileMocks = TestSeedFileMocks::default();
        for (model_name, sql) in request.chain {
            for seed in marker_names(&request.patterns.seed, &request.patterns.lexical, sql) {
                let failed: bool = found.failures.iter().any(|(name, _)| *name == seed);
                if failed || request.mocked.contains_key(&seed) || found.mocks.contains_key(&seed) {
                    continue;
                }
                match self.mock_sql(&seed) {
                    Some(Ok(mock_sql)) => {
                        found.mocks.insert(seed, mock_sql);
                    }
                    Some(Err(reason)) => found.failures.push((
                        seed,
                        SqlTestPlanWarning {
                            model_name: Some(model_name.to_owned()),
                            severity: "error",
                            message: format!("test '{}': {reason}", request.test_name),
                        },
                    )),
                    None => {}
                }
            }
        }
        found
    }
}

fn render(seed: &SqlTestPlanSeed, style: LiteralStyle) -> Result<String, String> {
    let fail = |reason: String| {
        Err(format!(
            "seed '{}' {reason}; mock it with a `__seed__{}` CTE",
            seed.name, seed.name
        ))
    };
    if let Some(encoding) = seed
        .encoding
        .as_deref()
        .filter(|encoding| !UTF8_ENCODINGS.contains(&encoding.to_ascii_lowercase().as_str()))
    {
        return fail(format!(
            "file {} is {encoding}, and a test reads only UTF-8 seed files",
            seed.path
        ));
    }
    let mut columns: Vec<(&str, &str)> = Vec::with_capacity(seed.columns.len());
    for (name, column_type) in &seed.columns {
        match column_type
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            Some(column_type) => columns.push((name, column_type)),
            None => return fail(format!("column {name} has no declared type")),
        }
    }
    if columns.is_empty() {
        return fail("declares no columns".to_owned());
    }
    let settings: CsvSettings = CsvSettings {
        delimiter: seed.delimiter.clone(),
        quotechar: seed.quotechar.clone(),
        escapechar: seed.escapechar.clone(),
        doublequote: seed.doublequote,
        skipinitialspace: seed.skipinitialspace,
        dialect_error: None,
    };
    let records: Vec<Vec<String>> =
        match seed_csv_records(&seed.file_path, &settings, MAX_SEED_FILE_MOCK_BYTES) {
            Ok(records) => records,
            Err(SeedCsvRecordsError::Unreadable(reason)) => {
                return fail(format!("file {} can't be read: {reason}", seed.path));
            }
            Err(SeedCsvRecordsError::TooLarge { bytes, limit }) => {
                return fail(format!(
                    "file {} holds {bytes} bytes, more than the {limit} a test reads from a file",
                    seed.path
                ));
            }
            Err(SeedCsvRecordsError::Invalid(reason)) => {
                return fail(format!("file {} is not valid CSV: {reason}", seed.path));
            }
        };
    let rows: usize = records.len().saturating_sub(1);
    if rows > MAX_SEED_FILE_MOCK_ROWS {
        return fail(format!(
            "file {} holds {rows} rows, more than the {MAX_SEED_FILE_MOCK_ROWS} a test reads from a file",
            seed.path
        ));
    }
    Ok(mock_sql(seed, &columns, &records, style))
}

/// The rows as hand-written mock SQL: typed `SELECT`s joined by `UNION ALL`, or none if empty.
fn mock_sql(
    seed: &SqlTestPlanSeed,
    columns: &[(&str, &str)],
    records: &[Vec<String>],
    style: LiteralStyle,
) -> String {
    let rows: &[Vec<String>] = records.get(1..).unwrap_or_default();
    let Some(header) = records.first().filter(|_| !rows.is_empty()) else {
        let projection: Vec<String> = columns
            .iter()
            .map(|(name, column_type)| format!("CAST(NULL AS {column_type}) AS {name}"))
            .collect();
        return format!(
            "SELECT {} FROM (SELECT 1 AS __sqlbuild_one) AS __sqlbuild_no_rows WHERE 1 = 0",
            projection.join(", ")
        );
    };
    let mut positions: HashMap<&str, usize> = HashMap::new();
    for (index, name) in header.iter().enumerate() {
        positions.insert(name.as_str(), index);
    }
    let mut selects: Vec<String> = Vec::with_capacity(rows.len());
    for (row_index, row) in rows.iter().enumerate() {
        let mut fields: Vec<String> = Vec::with_capacity(columns.len());
        for (name, column_type) in columns {
            let column_nulls: &[String] = seed
                .column_null_values
                .get(*name)
                .map_or(&[][..], Vec::as_slice);
            let value: String = match positions.get(name).and_then(|index| row.get(*index)) {
                Some(value)
                    if !seed.null_values.contains(value) && !column_nulls.contains(value) =>
                {
                    literal(value, style)
                }
                _ => "NULL".to_owned(),
            };
            fields.push(if row_index == 0 {
                format!("CAST({value} AS {column_type}) AS {name}")
            } else {
                format!("CAST({value} AS {column_type})")
            });
        }
        selects.push(format!("SELECT {}", fields.join(", ")));
    }
    selects.join(" UNION ALL ")
}

/// `value` as a text literal, with line breaks escaped where BigQuery-style escapes apply.
fn literal(value: &str, style: LiteralStyle) -> String {
    let prefix: &str = if style.national { "N" } else { "" };
    if style.backslash_escapes {
        let escaped: String = value
            .replace('\\', "\\\\")
            .replace('\'', "\\'")
            .replace('\n', "\\n")
            .replace('\r', "\\r");
        format!("{prefix}'{escaped}'")
    } else {
        format!("{prefix}'{}'", value.replace('\'', "''"))
    }
}
