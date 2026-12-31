//! Read one semantic file, refusing model definitions, templates and malformed filters.

use std::ops::Range;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::_helpers::file_positions::position;
use crate::semantic_files::_helpers::metric_filters::filter_problem;
use crate::semantic_files::constants::{
    FILTER_HELP, METRIC_TABLE, MODEL_TABLE, MODEL_TABLE_HELP, SEMANTIC_FILE_TABLES, TEMPLATE_HELP,
    TEMPLATE_OPENS,
};
use crate::semantic_files::models::SemanticFile;
use dagnet_project::orchestration_files::errors::FileError;

/// Each definition name a semantic file declares, with its table and the byte span of its key.
pub(crate) type DeclaredNames = Vec<(&'static str, String, Range<usize>)>;

/// The byte span of each metric's `filter` value, by metric name.
type FilterSpans = Vec<(String, Range<usize>)>;

/// An error at byte `offset` of `text`.
pub(crate) fn error_at(text: &str, offset: usize, message: String) -> FileError {
    FileError {
        message,
        position: position(text, offset),
        help: None,
    }
}

fn helped(text: &str, offset: usize, (message, help): (String, &str)) -> FileError {
    FileError {
        help: Some(help.to_owned()),
        ..error_at(text, offset, message)
    }
}

fn toml_error(text: &str, error: &toml::de::Error) -> FileError {
    let offset: usize = error.span().map_or(0, |span| span.start);
    error_at(text, offset, error.message().trim_end().to_owned())
}

fn templated(text: &str) -> bool {
    TEMPLATE_OPENS.iter().any(|open| text.contains(open))
}

/// The first key or string at or below `value` that opens a template, as its span.
fn template_span(value: &Spanned<DeValue<'_>>) -> Option<Range<usize>> {
    match value.get_ref() {
        DeValue::String(text) if templated(text) => Some(value.span()),
        DeValue::Array(items) => items.iter().find_map(template_span),
        DeValue::Table(table) => table.iter().find_map(|(key, value)| {
            templated(key.get_ref())
                .then(|| key.span())
                .or_else(|| template_span(value))
        }),
        _ => None,
    }
}

/// Refuse a table other than `[metric.*]` and `[semantic_view.*]`, and any template.
fn check_tables(text: &str, table: &DeTable<'_>) -> Result<(), FileError> {
    for (key, value) in table {
        let name: &str = key.get_ref();
        let start: usize = key.span().start;
        if name == MODEL_TABLE {
            let message = format!("[{MODEL_TABLE}.*] cannot be declared in a semantic file");
            return Err(helped(text, start, (message, MODEL_TABLE_HELP)));
        }
        if !SEMANTIC_FILE_TABLES.contains(&name) {
            let help: String = format!("use one of: {}", SEMANTIC_FILE_TABLES.join(", "));
            let message = format!("unknown semantic table '{name}'");
            return Err(helped(text, start, (message, &help)));
        }
        if let Some(span) = template_span(value) {
            let message = "semantic files cannot use {{ }} or {% %} templates".to_owned();
            return Err(helped(text, span.start, (message, TEMPLATE_HELP)));
        }
    }
    Ok(())
}

fn names(table: &DeTable<'_>) -> (DeclaredNames, FilterSpans) {
    let mut declared: DeclaredNames = Vec::new();
    let mut filters: FilterSpans = Vec::new();
    for kind in SEMANTIC_FILE_TABLES {
        let Some(DeValue::Table(entries)) = table.get(kind).map(Spanned::get_ref) else {
            continue;
        };
        for (key, entry) in entries {
            declared.push((kind, key.get_ref().to_string(), key.span()));
            let filter = match entry.get_ref() {
                DeValue::Table(fields) if kind == METRIC_TABLE => fields.get("filter"),
                _ => None,
            };
            if let Some(filter) = filter {
                filters.push((key.get_ref().to_string(), filter.span()));
            }
        }
    }
    (declared, filters)
}

/// The metrics and views `text` declares with their names' spans, or the first problem and where.
pub(crate) fn read_semantic_file(text: &str) -> Result<(SemanticFile, DeclaredNames), FileError> {
    let table = DeTable::parse(text).map_err(|error| toml_error(text, &error))?;
    check_tables(text, table.get_ref())?;
    let file: SemanticFile = toml::from_str(text).map_err(|error| toml_error(text, &error))?;
    let (declared, filters) = names(table.get_ref());
    for (name, span) in filters {
        let problem: Option<String> = file.metric.get(&name).and_then(filter_problem);
        if let Some(problem) = problem {
            let message: String = format!("metric '{name}' {problem}");
            return Err(helped(text, span.start, (message, FILTER_HELP)));
        }
    }
    Ok((file, declared))
}
