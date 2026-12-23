//! SQLBuild codes and dialect-specific diagnostic evidence.

use crate::parse_guard::main::polyglot_parse_options::polyglot_parse_options;
use crate::semantic_validation::_helpers::catalog::diagnostic_row;
use crate::semantic_validation::_helpers::function_names;
use crate::semantic_validation::_helpers::sqlite_temporal_casts;
use crate::semantic_validation::_helpers::truth_tests;
use crate::semantic_validation::_helpers::type_locations::located_spans;
use crate::semantic_validation::models::DiagnosticRow;
use crate::semantic_validation::types::SpannedFinding;
use polyglot_sql::expressions::Select;
use polyglot_sql::{
    Dialect, DialectType, Expression, ExpressionWalk, ValidationError, ValidationResult,
    ValidationSchema, ValidationSeverity,
};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static UNKNOWN_IN_TABLE: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r"^Unknown column '([^']+)' in table '([^']+)'").map_err(|error| error.to_string())
});

const UNKNOWN_COLUMN: &str = "E201";
const UNKNOWN_FUNCTION: &str = "E202";
const DUCKDB_KEYWORD_FUNCTIONS: [&str; 4] = [
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "LOCALTIME",
    "LOCALTIMESTAMP",
];
const ORDER_BY: &str = "ORDER BY";
const ERROR: &str = "error";
static COLUMN: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r"(?:Unknown column|Ambiguous column reference|JOIN USING column) '([^']+)'")
        .map_err(|error| error.to_string())
});
static ALIAS: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r"^(?:Unknown column '([^']+)'(?: in table '[^']+'| \(not found in any referenced table\))|Ambiguous unqualified column '([^']+)' found in [0-9]+ referenced tables)$").map_err(|error| error.to_string())
});
static FUNCTION: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r"^Unknown function '([^']+)' for dialect ").map_err(|error| error.to_string())
});
static VALUES: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r"(?i)^Unknown column '(column([1-9][0-9]*))'$").map_err(|error| error.to_string())
});
static CONTEXTS: LazyLock<Result<Vec<(&str, Regex)>, String>> = LazyLock::new(|| {
    [
        ("JOIN USING", r"\bUSING\s*\("),
        ("QUALIFY", r"\bQUALIFY\b"),
        ("HAVING", r"\bHAVING\b"),
        ("GROUP BY", r"\bGROUP\s+BY\b"),
        (ORDER_BY, r"\bORDER\s+BY\b"),
        ("WINDOW PARTITION BY", r"\bPARTITION\s+BY\b"),
        ("JOIN ON", r"\bON\b"),
        ("WHERE", r"\bWHERE\b"),
        ("SELECT", r"\bSELECT\b"),
    ]
    .into_iter()
    .map(compile_context)
    .collect()
});

fn compile_context(
    (label, pattern): (&'static str, &'static str),
) -> Result<(&'static str, Regex), String> {
    Ok((
        label,
        Regex::new(&format!("(?i){pattern}")).map_err(|error| error.to_string())?,
    ))
}

pub(crate) fn column_pattern() -> Result<&'static Regex, String> {
    COLUMN.as_ref().map_err(Clone::clone)
}

struct DiagnosticContext<'a> {
    sql: &'a str,
    dialect: DialectType,
    statements: Option<polyglot_sql::Result<Vec<Expression>>>,
}

impl DiagnosticContext<'_> {
    fn parsed(&mut self) -> &polyglot_sql::Result<Vec<Expression>> {
        self.statements.get_or_insert_with(|| {
            Dialect::get(self.dialect).parse_with_options(self.sql, &polyglot_parse_options())
        })
    }

    fn map(&mut self, mut error: ValidationError) -> Result<Option<ValidationError>, String> {
        if error.code.starts_with('B') {
            return Ok(Some(error));
        }
        let Some(code) = sqlbuild_code(&error.code) else {
            return Ok(None);
        };
        if let Some(start) = error.start {
            (error.line, error.column) = line_column(self.sql, start);
        }
        if self.dialect == DialectType::Snowflake
            && (VALUES
                .as_ref()
                .map_err(Clone::clone)?
                .is_match(&error.message)
                || ALIAS
                    .as_ref()
                    .map_err(Clone::clone)?
                    .is_match(&error.message))
        {
            for expression in self.parsed().iter().flatten() {
                for node in expression.dfs() {
                    if let Expression::Select(select) = node
                        && select_proves(select, &error)?
                    {
                        return Ok(None);
                    }
                }
            }
        }
        if self.dialect == DialectType::DuckDB
            && error.code == UNKNOWN_FUNCTION
            && let Some(captures) = FUNCTION
                .as_ref()
                .map_err(Clone::clone)?
                .captures(&error.message)
            && DUCKDB_KEYWORD_FUNCTIONS
                .iter()
                .any(|keyword| keyword.eq_ignore_ascii_case(&captures[1]))
            && keyword_calls_only(self.parsed(), &captures[1])
        {
            return Ok(None);
        }
        if let Some(captures) = column_pattern()?.captures(&error.message) {
            let name = captures[1].rsplit('.').next().unwrap_or(&captures[1]);
            let occurrences = occurrences(self.sql, name);
            if let Some(&first) = occurrences.first() {
                if error.line.is_none() && occurrences.len() == 1 {
                    (error.line, error.column) =
                        line_column(self.sql, self.sql[..first].chars().count());
                }
                if let Some(context) = context(&self.sql[..first])? {
                    error.message.push_str(&format!(" (context: {context})"));
                }
            }
        }
        if error.code.starts_with('W') {
            error.severity = ValidationSeverity::Error;
        }
        error.code = code;
        Ok(Some(error))
    }
}

/// Why `name` is unknown in `table`, which declares it as `declared`, only in another case.
pub(crate) fn case_only_note(name: &str, table: &str, declared: &str) -> String {
    format!(
        "'{table}' declares '{declared}', which differs from '{name}' only in case, and quoted \
         names keep their case; declare the column as the warehouse stores it"
    )
}

/// `rows` with each unknown column that a table of `schema` declares only in another case saying so, with both spellings.
pub(crate) fn with_case_only_notes(
    mut rows: Vec<DiagnosticRow>,
    schema: &ValidationSchema,
) -> Result<Vec<DiagnosticRow>, String> {
    let pattern = UNKNOWN_IN_TABLE.as_ref().map_err(Clone::clone)?;
    for row in &mut rows {
        let Some(captures) = pattern.captures(&row.message) else {
            continue;
        };
        let (name, table) = (&captures[1], &captures[2]);
        let unquoted = |text: &str| text.trim_matches('"').to_owned();
        let declared: Option<String> = schema
            .tables
            .iter()
            .filter(|candidate| unquoted(&candidate.name).eq_ignore_ascii_case(table))
            .flat_map(|candidate| &candidate.columns)
            .map(|column| unquoted(&column.name))
            .find(|column| column != name && column.eq_ignore_ascii_case(name));
        if let Some(declared) = declared {
            let note = case_only_note(name, table, &declared);
            row.message.push_str(&format!("; {note}"));
        }
    }
    Ok(rows)
}

pub(crate) fn map_diagnostics(
    sql: &str,
    dialect: DialectType,
    result: ValidationResult,
) -> Result<ValidationResult, String> {
    let mut context = DiagnosticContext {
        sql,
        dialect,
        statements: None,
    };
    let mut native = result.errors;
    place_type_findings(sql, dialect, &mut native)?;
    let mut errors: Vec<ValidationError> = Vec::with_capacity(native.len());
    for error in native {
        if let Some(error) = context.map(error)? {
            errors.push(error);
        }
    }
    errors.extend(function_names::unsupported_function_errors(sql, dialect));
    errors.extend(truth_tests::unsupported_truth_test_errors(sql, dialect));
    errors.extend(sqlite_temporal_casts::sqlite_temporal_cast_warnings(
        sql, dialect,
    ));
    let valid = !errors
        .iter()
        .any(|error| error.severity == ValidationSeverity::Error);
    Ok(ValidationResult { valid, errors })
}

/// Point each position-less cast, literal and set-operation error at its own expression.
fn place_type_findings(
    sql: &str,
    dialect: DialectType,
    errors: &mut [ValidationError],
) -> Result<(), String> {
    let findings: Vec<SpannedFinding<'_>> = errors
        .iter()
        .map(|error| {
            (
                error.code.as_str(),
                error.message.as_str(),
                error.start.zip(error.end),
            )
        })
        .collect();
    let spans: Vec<Option<(usize, usize)>> = located_spans(sql, &dialect.to_string(), &findings)?;
    for (error, span) in errors.iter_mut().zip(spans) {
        if error.start.is_none()
            && let Some((start, end)) = span
        {
            error.start = Some(start);
            error.end = Some(end);
        }
    }
    Ok(())
}

pub(crate) fn sqlbuild_code(code: &str) -> Option<String> {
    let direct = match code {
        "E001" | "E002" | "E003" | "E004" | "E200" => Some("B000"),
        "E201" => Some("B002"),
        "E221" => Some("B003"),
        "E222" => Some("B004"),
        "E223" => Some("B005"),
        "E202" => Some("B101"),
        "E203" => Some("B102"),
        _ => None,
    };
    if let Some(code) = direct {
        return Some(code.to_owned());
    }
    let number = match code.get(1..)?.parse::<usize>() {
        Ok(number) => number,
        Err(_) => return None,
    };
    if code.starts_with('E')
        && matches!(number, 210..=219 | 230..=234 | 240..=248 | 250..=266 | 268..=273 | 275..=288)
    {
        return Some(format!("B{number}"));
    }
    if code.starts_with('W') {
        return implicit_conversion_code(number).map(str::to_owned);
    }
    None
}

/// Maps implicit-conversion findings to blocking codes; each has an explicit-CAST remedy.
fn implicit_conversion_code(number: usize) -> Option<&'static str> {
    match number {
        210 => Some("B217"),
        211 => Some("B212"),
        212 => Some("B214"),
        213 => Some("B218"),
        214 => Some("B215"),
        215 => Some("B211"),
        216 => Some("B213"),
        _ => None,
    }
}

fn occurrences(sql: &str, name: &str) -> Vec<usize> {
    sql.match_indices(name)
        .filter_map(|(offset, _)| {
            let word = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
            (!sql[..offset].chars().next_back().is_some_and(word)
                && !sql[offset + name.len()..].chars().next().is_some_and(word))
            .then_some(offset)
        })
        .collect()
}

fn context(prefix: &str) -> Result<Option<&'static str>, String> {
    let mut latest = None;
    for (label, pattern) in CONTEXTS.as_ref().map_err(Clone::clone)? {
        if let Some(found) = pattern.find_iter(prefix).last()
            && latest.is_none_or(|(start, _)| found.start() > start)
        {
            latest = Some((found.start(), *label));
        }
    }
    let Some((start, label)) = latest else {
        return Ok(None);
    };
    if label == ORDER_BY
        && let Some(over) = prefix.to_ascii_uppercase().rfind("OVER")
        && (over > start
            || prefix[over..].matches('(').count() > prefix[over..].matches(')').count())
    {
        return Ok(Some("WINDOW ORDER BY"));
    }
    Ok(Some(label))
}

fn line_column(sql: &str, offset: usize) -> (Option<usize>, Option<usize>) {
    let mut line = 1;
    let mut column = 1;
    for ch in sql.chars().take(offset) {
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (Some(line), Some(column))
}

fn unqualified(expression: &Expression, name: &str) -> bool {
    if let Expression::Column(column) = expression {
        return column.table.is_none()
            && !column.name.quoted
            && column.name.name.eq_ignore_ascii_case(name);
    }
    if matches!(expression, Expression::Select(_)) {
        return false;
    }
    expression
        .children()
        .iter()
        .any(|child| unqualified(child, name))
}

fn keyword_calls_only(parsed: &polyglot_sql::Result<Vec<Expression>>, name: &str) -> bool {
    let mut calls = parsed
        .iter()
        .flatten()
        .flat_map(|expression| expression.dfs())
        .filter_map(|node| match node {
            Expression::Function(function) if function.name.eq_ignore_ascii_case(name) => {
                Some(function.no_parens)
            }
            _ => None,
        })
        .peekable();
    calls.peek().is_some() && calls.all(|no_parens| no_parens)
}

fn select_proves(select: &Select, error: &ValidationError) -> Result<bool, String> {
    if let Some(captures) = VALUES
        .as_ref()
        .map_err(Clone::clone)?
        .captures(&error.message)
    {
        let ordinal = match captures[2].parse::<usize>() {
            Ok(ordinal) => ordinal,
            Err(_) => return Ok(false),
        };
        if !select.joins.is_empty() {
            return Ok(false);
        }
        let Some(from) = &select.from else {
            return Ok(false);
        };
        let [Expression::Values(values)] = from.expressions.as_slice() else {
            return Ok(false);
        };
        if values.alias.is_some()
            || !values.column_aliases.is_empty()
            || values.expressions.is_empty()
            || values
                .expressions
                .iter()
                .any(|row| row.expressions.len() < ordinal)
        {
            return Ok(false);
        }
        for projection in &select.expressions {
            let value = match projection {
                Expression::Alias(alias) => &alias.this,
                other => other,
            };
            if let Expression::Column(column) = value
                && column.table.is_none()
                && !column.name.quoted
                && column.name.name.eq_ignore_ascii_case(&captures[1])
                && column.span.is_some_and(|span| {
                    Some(span.line) == error.line && Some(span.column) == error.column
                })
            {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    let Some(captures) = ALIAS
        .as_ref()
        .map_err(Clone::clone)?
        .captures(&error.message)
    else {
        return Ok(false);
    };
    let Some(name) = captures
        .get(1)
        .or_else(|| captures.get(2))
        .map(|name| name.as_str().to_ascii_lowercase())
    else {
        return Ok(false);
    };
    let mut aliases: HashSet<String> = HashSet::new();
    for projection in &select.expressions {
        let (expression, alias) = match projection {
            Expression::Alias(alias) => (
                &alias.this,
                (!alias.alias.quoted).then_some(alias.alias.name.to_ascii_lowercase()),
            ),
            other => (other, None),
        };
        if error.code == UNKNOWN_COLUMN && aliases.contains(&name) && unqualified(expression, &name)
        {
            return Ok(true);
        }
        if let Some(alias) = alias {
            aliases.insert(alias);
        }
    }
    if !aliases.contains(&name) {
        return Ok(false);
    }
    if error.code == UNKNOWN_COLUMN {
        return Ok(select
            .where_clause
            .as_ref()
            .is_some_and(|clause| unqualified(&clause.this, &name)));
    }
    Ok(select.order_by.as_ref().is_some_and(|order| {
        order
            .expressions
            .iter()
            .any(|ordered| unqualified(&ordered.this, &name))
    }))
}

pub(crate) fn binding_diagnostics(
    sql: &str,
    dialect: &str,
    rows: Vec<DiagnosticRow>,
) -> Result<Vec<DiagnosticRow>, String> {
    let errors: Vec<ValidationError> = rows
        .into_iter()
        .map(|row| ValidationError {
            code: row.code,
            message: row.message,
            line: row.line,
            column: row.column,
            start: row.start,
            end: row.end,
            severity: if row.severity == ERROR {
                ValidationSeverity::Error
            } else {
                ValidationSeverity::Warning
            },
        })
        .collect();
    let result = map_diagnostics(
        sql,
        dialect.parse().map_err(|error| format!("{error}"))?,
        ValidationResult {
            valid: false,
            errors,
        },
    )?;
    Ok(result.errors.into_iter().map(diagnostic_row).collect())
}
