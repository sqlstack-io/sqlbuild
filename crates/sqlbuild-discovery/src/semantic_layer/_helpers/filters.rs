//! The names a filter condition reads, and the checks on a model header's metric filters and aggregated column types.

use sqlbuild_model_config::semantic_layer::models::{MetricKind, SemanticMetric};
use sqlbuild_sqltext::sql_scan::main::quote_end::quote_end;
use sqlbuild_sqltext::sql_scan::models::QuotePolicy;

use crate::models::DiscoveryFailure;
use crate::semantic_layer::_helpers::dimensions::declares_dimension;
use crate::semantic_layer::_helpers::expressions::read_names;
use crate::semantic_layer::_helpers::metrics::Unresolved;
use crate::semantic_layer::_helpers::positions::header_position;
use crate::semantic_layer::_helpers::problems::{failure, is_column};
use crate::semantic_layer::constants::{
    FILTER_WORDS, NON_NUMERIC_TYPES, NUMERIC_AGGREGATIONS, PATH_SEPARATOR,
};
use crate::semantic_layer::models::LayerModel;

/// Whether `byte` may be part of a binding's name, such as `CTX:region`.
fn in_binding(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b':'
}

/// The index after the parenthesized arguments starting at `index`, skipping quoted text.
fn arguments_end(bytes: &[u8], mut index: usize) -> usize {
    let mut depth: usize = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\'' | b'"' => {
                index = quote_end(bytes, index, QuotePolicy::COMPILER).unwrap_or(bytes.len());
                continue;
            }
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

/// `condition` with each value it binds, such as `@@CTX:region` or `@enum("tier").GOLD`, each typed literal's type word, such as `date '2025-01-01'`, each field after a `:`, such as `props:tier`, and each of `FILTER_WORDS` read as no name.
fn without_values(condition: &str) -> String {
    let bytes: &[u8] = condition.as_bytes();
    let mut kept: String = String::with_capacity(condition.len());
    let mut index: usize = 0;
    while index < bytes.len() {
        let byte: u8 = bytes[index];
        if byte == b'\'' || byte == b'"' {
            let end: usize = quote_end(bytes, index, QuotePolicy::COMPILER).unwrap_or(bytes.len());
            kept.push_str(&condition[index..end]);
            index = end;
        } else if byte == b'@' {
            index += 1;
            while index < bytes.len() && (bytes[index] == b'@' || in_binding(bytes[index])) {
                index += 1;
            }
            if bytes.get(index) == Some(&b'(') {
                index = arguments_end(bytes, index);
            }
            while bytes.get(index) == Some(&b'.') {
                index += 1;
                while index < bytes.len() && in_binding(bytes[index]) {
                    index += 1;
                }
            }
            kept.push('0');
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            let start: usize = index;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric()
                    || bytes[index] == b'_'
                    || bytes[index] == b'.')
            {
                index += 1;
            }
            let quoted_next: bool = bytes[index..]
                .iter()
                .find(|byte| !byte.is_ascii_whitespace())
                == Some(&b'\'');
            let field: bool = start > 0 && bytes[start - 1] == b':';
            let word: String = condition[start..index].to_ascii_lowercase();
            if quoted_next || field || FILTER_WORDS.contains(&word.as_str()) {
                kept.push(' ');
            } else {
                kept.push_str(&condition[start..index]);
            }
        } else {
            kept.push(byte as char);
            index += 1;
        }
    }
    kept
}

/// Each dimension or column name `condition` reads, in order.
pub(crate) fn filter_names(condition: &str) -> Vec<String> {
    read_names(&without_values(condition))
}

/// Whether a declared column type such as `VARCHAR(20)` or `timestamp with time zone` holds no numbers.
fn is_non_numeric(declared: &str) -> bool {
    let lowered: String = declared.trim().to_ascii_lowercase();
    let base: &str = lowered
        .split(|c: char| c == '(' || c == '[' || c.is_ascii_whitespace())
        .next()
        .unwrap_or_default();
    NON_NUMERIC_TYPES.contains(&base)
}

/// The type `model`'s header declares for `column`, compared without case.
fn declared_type<'a>(model: &'a LayerModel, column: &str) -> Option<&'a str> {
    let (_, typed) = model
        .semantics
        .columns
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(column))?;
    typed.as_deref()
}

/// Why `metric` sums or averages a column whose declared type holds no numbers, if it does.
fn metric_type_problem(model: &LayerModel, metric: &SemanticMetric) -> Option<DiscoveryFailure> {
    let MetricKind::Aggregation { agg, expr } = &metric.kind else {
        return None;
    };
    if !NUMERIC_AGGREGATIONS.contains(&agg.as_str()) || !is_column(expr) {
        return None;
    }
    let typed: &str = declared_type(model, expr)?;
    if !is_non_numeric(typed) {
        return None;
    }
    let problem: Unresolved = (
        format!("takes {agg} of column '{expr}', whose type {typed} holds no numbers"),
        Some("aggregate a numeric column, or count it with count or count_distinct".to_owned()),
    );
    let site = (
        model.path.as_str(),
        header_position(&model.contents, &metric.name, true),
    );
    Some(failure(
        site,
        &format!("semantic metric '{}'", metric.name),
        problem,
    ))
}

/// The first header metric that sums or averages a column whose declared type holds no numbers.
pub(crate) fn header_type_problem(model: &LayerModel) -> Option<DiscoveryFailure> {
    model
        .semantics
        .model
        .metrics
        .iter()
        .find_map(|metric| metric_type_problem(model, metric))
}

/// The start and end columns of a snapshot's validity, which it writes beside the columns its header declares.
fn validity_columns(model: &LayerModel) -> impl Iterator<Item = &String> {
    model
        .semantics
        .model
        .entities
        .iter()
        .filter_map(|entity| entity.validity.as_ref())
        .flat_map(|(start, end)| [start, end])
}

/// Whether a header metric filter may read `name`: a column the header declares, a snapshot's validity column, or one of the model's dimensions.
fn readable(model: &LayerModel, name: &str) -> bool {
    name.contains(PATH_SEPARATOR)
        || name.contains('.')
        || declares_dimension(model, name)
        || validity_columns(model).any(|column| column.eq_ignore_ascii_case(name))
        || model
            .semantics
            .columns
            .iter()
            .any(|(column, _)| column.eq_ignore_ascii_case(name))
}

/// The first name `filter` reads that `model` declares as no column or dimension.
fn unknown_name(model: &LayerModel, filter: &str) -> Option<String> {
    filter_names(filter)
        .into_iter()
        .find(|name| !readable(model, name))
}

/// Why `metric`'s filter names a column the header's `columns` don't declare, if it does.
fn metric_filter_problem(model: &LayerModel, metric: &SemanticMetric) -> Option<DiscoveryFailure> {
    let unknown: String = unknown_name(model, metric.filter.as_deref()?)?;
    let problem: Unresolved = (
        format!(
            "filters on '{unknown}', which model '{}' does not declare as a column or dimension",
            model.name
        ),
        Some("declare it in columns (...), or fix the name".to_owned()),
    );
    let site = (
        model.path.as_str(),
        header_position(&model.contents, &metric.name, true),
    );
    Some(failure(
        site,
        &format!("semantic metric '{}'", metric.name),
        problem,
    ))
}

/// The first header metric filter naming a column the header's `columns` don't declare.
pub(crate) fn header_filter_problem(model: &LayerModel) -> Option<DiscoveryFailure> {
    if model.semantics.columns.is_empty() || model.schema_bound {
        return None;
    }
    model
        .semantics
        .model
        .metrics
        .iter()
        .find_map(|metric| metric_filter_problem(model, metric))
}
