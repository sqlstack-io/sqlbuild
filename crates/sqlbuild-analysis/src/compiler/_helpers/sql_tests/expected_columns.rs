//! Expected-output column names read syntactically from an `__expected__` CTE body.

use std::collections::{BTreeMap, HashSet};

use serde_json::json;
use sqlbabel_syntax::expressions::names::models::Identifier;
use sqlbabel_syntax::expressions::queries::models::Select;
use sqlbabel_syntax::{Expression, Parsed};
use sqlbuild_sqltext::sql_scan::models::LexicalSyntax;

use crate::analysis_route::types::NativeDialect;
use crate::compiler::_helpers::sql_tests::extraction::{
    empty_fixture_marker_matches, generic_syntax,
};
use crate::compiler::models::SqlTestCte;
use crate::sql_tree::main::parseable_sql::parseable_sql;

/// Prefix of the planner error for an expected CTE whose output columns can't be read.
pub(crate) const UNREADABLE_COLUMNS_ERROR_PREFIX: &str = "sql_test_expected_columns:";

/// Why the output columns of an expected body can't be read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UnreadableColumns {
    /// The body doesn't parse whole in the dialect: the parser's reason, at a line and column of the authored body.
    Unparsed {
        reason: String,
        line: usize,
        column: usize,
    },
    /// The body parses, but its output columns aren't each one distinct bare column or alias: why.
    Unnamed(String),
}

/// The authored output column identifiers of `sql`, its relation markers read as plain names.
pub(crate) fn expected_columns(
    sql: &str,
    parser: &dyn NativeDialect,
    lexical: &LexicalSyntax,
) -> Result<Vec<String>, UnreadableColumns> {
    let (parsed_sql, map) = parseable_sql(sql, parser.name(), lexical).map_err(|error| {
        UnreadableColumns::Unnamed(format!("its relation markers can't be read: {error}"))
    })?;
    let unparsed = |reason: String, offset: usize| {
        let characters = parsed_sql
            .char_indices()
            .take_while(|(byte, _)| *byte < offset)
            .count();
        let (line, column) = map.start(characters);
        UnreadableColumns::Unparsed {
            reason,
            line,
            column,
        }
    };
    let mut statements = match parser.parse(&parsed_sql) {
        Ok(Parsed { statements, gaps }) => match gaps.first() {
            None => statements,
            Some(gap) => {
                return Err(unparsed(
                    format!("it can't read {}", gap.construct),
                    gap.start,
                ));
            }
        },
        Err(gap) => return Err(unparsed(gap.message, gap.offset)),
    };
    let statement = match (statements.pop(), statements.is_empty()) {
        (Some(statement), true) => statement,
        _ => {
            return Err(UnreadableColumns::Unnamed("it isn't one query".to_owned()));
        }
    };
    let columns: Vec<String> = query_columns(&statement, &AuthoredSource::new(&parsed_sql))
        .map_err(UnreadableColumns::Unnamed)?;
    if columns.is_empty() {
        return Err(UnreadableColumns::Unnamed("it names no columns".to_owned()));
    }
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(repeated) = columns
        .iter()
        .find(|column| !seen.insert(normalized_identifier(column)))
    {
        return Err(UnreadableColumns::Unnamed(format!(
            "it names column {repeated} twice"
        )));
    }
    Ok(columns)
}

/// Each mock table function's columns; a mock whose columns can't be read is left out, so its `PARTITION BY` keeps its authored form.
pub(crate) fn mock_table_function_columns(
    mocks: &BTreeMap<String, String>,
    (parser, lexical): (&dyn NativeDialect, &LexicalSyntax),
) -> BTreeMap<String, Vec<String>> {
    mocks
        .iter()
        .filter_map(|(name, sql)| match expected_columns(sql, parser, lexical) {
            Ok(columns) => Some((name.clone(), columns)),
            Err(UnreadableColumns::Unparsed { .. } | UnreadableColumns::Unnamed(_)) => None,
        })
        .collect()
}

/// The columns one `(test, file, model)` step lists, none for an empty fixture; unreadable ones are an error.
pub(crate) fn step_expected_columns(
    sql: &str,
    parsers: (&dyn NativeDialect, &LexicalSyntax),
    (test_name, file_label, model): (&str, &str, &str),
) -> Result<Option<Vec<String>>, String> {
    let cte = format!("__expected__{model}");
    let compared = format!("model '{model}' by name");
    labelled_columns(sql, parsers, (test_name, file_label, &cte), &compared)
}

/// The columns a macro, UDF or table function test's expected CTE lists, compared by position with its actual CTE.
pub(crate) fn direct_expected_columns(
    (test_name, file_label): (&str, &str),
    (expected, actual): (&SqlTestCte, &SqlTestCte),
    parsers: (&dyn NativeDialect, &LexicalSyntax),
) -> Result<Option<Vec<String>>, String> {
    let compared = format!("{} by position", actual.name);
    let label = (test_name, file_label, &*expected.name);
    labelled_columns(&expected.sql_body, parsers, label, &compared)
}

/// The columns `sql` lists, none for an empty fixture; unreadable ones are an error naming the `(test, file, CTE)` and what its rows are `compared` with.
fn labelled_columns(
    sql: &str,
    (parser, lexical): (&dyn NativeDialect, &LexicalSyntax),
    (test_name, file_label, cte): (&str, &str, &str),
    compared: &str,
) -> Result<Option<Vec<String>>, String> {
    if empty_fixture_marker_matches(sql, &generic_syntax())? {
        return Ok(None);
    }
    expected_columns(sql, parser, lexical)
        .map(Some)
        .map_err(|unreadable| {
            let (message, help) = match unreadable {
                UnreadableColumns::Unparsed {
                    reason,
                    line,
                    column,
                } => (
                    format!(
                        "SQL test '{test_name}' in '{file_label}': {cte} doesn't parse as {} SQL \
                         at line {line}, column {column} of its body: {reason}",
                        parser.name()
                    ),
                    format!(
                        "write {cte} in {} SQL, so its columns can be compared with {compared}",
                        parser.name()
                    ),
                ),
                UnreadableColumns::Unnamed(why) => (
                    format!(
                        "SQL test '{test_name}' in '{file_label}': the columns of {cte} can't be \
                         read, because {why}, so its rows can't be compared with {compared}"
                    ),
                    "give every column one distinct name, as a bare column or an alias".to_owned(),
                ),
            };
            let payload = json!({"message": message, "help": help});
            format!("{UNREADABLE_COLUMNS_ERROR_PREFIX}{payload}")
        })
}

/// Fold an authored identifier to the case-insensitive name used for column matching.
pub(crate) fn normalized_identifier(identifier: &str) -> String {
    let unquoted = match identifier.chars().next() {
        Some('"') => identifier.trim_matches('"').replace("\"\"", "\""),
        Some('`') => identifier.trim_matches('`').replace("``", "`"),
        Some('[') => identifier
            .trim_start_matches('[')
            .trim_end_matches(']')
            .replace("]]", "]"),
        _ => identifier.to_string(),
    };
    unquoted.to_lowercase()
}

struct AuthoredSource<'a> {
    sql: &'a str,
    char_offsets: Vec<usize>,
}

impl<'a> AuthoredSource<'a> {
    fn new(sql: &'a str) -> Self {
        let mut char_offsets: Vec<usize> = sql.char_indices().map(|(offset, _)| offset).collect();
        char_offsets.push(sql.len());
        Self { sql, char_offsets }
    }

    /// Return the identifier exactly as written, including its quoting.
    fn identifier(&self, identifier: &Identifier) -> Option<String> {
        let Some(span) = identifier.span.as_ref() else {
            return (!identifier.quoted).then(|| identifier.name.clone());
        };
        let start = *self.char_offsets.get(span.start)?;
        let end = *self.char_offsets.get(span.end)?;
        let text = self.sql.get(start..end)?;
        let consistent = if identifier.quoted {
            text.chars().count() >= identifier.name.chars().count() + 2
        } else {
            text == identifier.name
        };
        consistent.then(|| text.to_string())
    }
}

fn query_columns(
    expression: &Expression,
    source: &AuthoredSource<'_>,
) -> Result<Vec<String>, String> {
    match expression {
        Expression::Select(select) => select_columns(select, source),
        Expression::Union(union) => query_columns(&union.left, source),
        Expression::Intersect(intersect) => query_columns(&intersect.left, source),
        Expression::Except(except) => query_columns(&except.left, source),
        Expression::Paren(paren) => query_columns(&paren.this, source),
        Expression::Subquery(subquery) if subquery.column_aliases.is_empty() => {
            query_columns(&subquery.this, source)
        }
        Expression::Values(values) => identifiers(&values.column_aliases, source),
        _ => Err("it isn't a query".to_owned()),
    }
}

fn select_columns(select: &Select, source: &AuthoredSource<'_>) -> Result<Vec<String>, String> {
    if let [Expression::Star(star)] = select.expressions.as_slice() {
        if star.table.is_some()
            || star.except.is_some()
            || star.replace.is_some()
            || star.rename.is_some()
            || !select.joins.is_empty()
        {
            return Err(star_names_none());
        }
        let Some([relation]) = select.from.as_ref().map(|from| from.expressions.as_slice()) else {
            return Err(star_names_none());
        };
        return aliased_values_columns(relation, source);
    }
    select
        .expressions
        .iter()
        .enumerate()
        .map(|(index, projection)| {
            projection_column(projection, source).ok_or_else(|| {
                format!(
                    "its output column {} is neither a bare column nor an alias",
                    index + 1
                )
            })
        })
        .collect()
}

/// The alias list a `SELECT *` over aliased `VALUES` reads its columns from, or why it names none.
fn aliased_values_columns(
    relation: &Expression,
    source: &AuthoredSource<'_>,
) -> Result<Vec<String>, String> {
    match relation {
        Expression::Subquery(subquery) if matches!(subquery.this, Expression::Values(_)) => {
            identifiers(&subquery.column_aliases, source)
        }
        Expression::Values(values) => identifiers(&values.column_aliases, source),
        _ => Err(star_names_none()),
    }
}

fn star_names_none() -> String {
    "its SELECT * names no columns".to_owned()
}

fn projection_column(projection: &Expression, source: &AuthoredSource<'_>) -> Option<String> {
    match projection {
        Expression::Alias(alias) if alias.column_aliases.is_empty() => {
            source.identifier(&alias.alias)
        }
        Expression::Column(column) => source.identifier(&column.name),
        _ => None,
    }
}

fn identifiers(
    identifiers: &[Identifier],
    source: &AuthoredSource<'_>,
) -> Result<Vec<String>, String> {
    if identifiers.is_empty() {
        return Err("its VALUES names no columns".to_owned());
    }
    identifiers
        .iter()
        .map(|identifier| {
            source
                .identifier(identifier)
                .ok_or_else(|| format!("its column {} can't be read as written", identifier.name))
        })
        .collect()
}
