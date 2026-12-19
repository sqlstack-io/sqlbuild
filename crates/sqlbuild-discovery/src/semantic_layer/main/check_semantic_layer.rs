//! Refuse the first reference a model header or semantic file makes to something the project does not declare, as `DeclarationParseError` (D013).

use sqlbuild_model_config::semantic_layer::models::{MetricKind, SemanticModel};

use crate::_helpers::file_positions::{position, positioned_failure};
use crate::models::{DiscoveryFailure, FailureKind};
use crate::orchestration_files::errors::FileError;
use crate::orchestration_files::models::FilePosition;
use crate::semantic_files::models::{Declared, FilterEntry, MetricEntry, SemanticFiles, ViewEntry};
use crate::semantic_layer::_helpers::dimensions::DimensionNames;
use crate::semantic_layer::_helpers::expressions::read_names;
use crate::semantic_layer::_helpers::metrics::{MetricNames, Unresolved};
use crate::semantic_layer::constants::SEMANTIC_KEY;
use crate::semantic_layer::models::{LayerModel, TimeSpineSetting};

/// Where a problem is reported: a file and a position in it.
type Site<'a> = (&'a str, FilePosition);

/// `D013` at `site` for `what`'s problem.
fn failure((path, at): Site<'_>, what: &str, (message, help): Unresolved) -> DiscoveryFailure {
    let error = FileError {
        message: format!("{what} {message}"),
        position: at,
        help,
    };
    positioned_failure(FailureKind::Declaration, path, error)
}

/// Where `word` is first written as a whole word after the header's `semantic` key, or line 1.
fn header_position(model: &LayerModel, word: &str) -> FilePosition {
    let text: &str = &model.contents;
    let start: usize = text.find(SEMANTIC_KEY).unwrap_or(0);
    let is_name = |character: char| character.is_ascii_alphanumeric() || character == '_';
    let found: Option<usize> = text[start..]
        .match_indices(word)
        .map(|(offset, _)| start + offset)
        .find(|&offset| {
            let before: bool = text[..offset]
                .chars()
                .next_back()
                .is_none_or(|c| !is_name(c));
            let after: bool = text[offset + word.len()..]
                .chars()
                .next()
                .is_none_or(|c| !is_name(c));
            before && after
        });
    found.map_or(FilePosition { line: 1, column: 1 }, |offset| {
        position(text, offset)
    })
}

/// Whether `expr` is one bare column name.
fn is_column(expr: &str) -> bool {
    !expr.is_empty() && expr.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The columns `semantics` reads by name, each with what reads it.
fn read_columns(semantics: &SemanticModel) -> Vec<(String, String)> {
    let mut read: Vec<(String, String)> = Vec::new();
    if let Some(time) = &semantics.default_time_dimension {
        read.push((time.column.clone(), "default_time_dimension".to_owned()));
    }
    for dimension in &semantics.dimensions {
        if dimension.expr.is_none() {
            read.push((
                dimension.name.clone(),
                format!("dimension '{}'", dimension.name),
            ));
        }
    }
    for metric in &semantics.metrics {
        if let MetricKind::Aggregation { expr, .. } = &metric.kind
            && is_column(expr)
        {
            read.push((expr.clone(), format!("metric '{}'", metric.name)));
        }
    }
    read
}

/// The first problem in one model header's semantics.
fn header_problem(model: &LayerModel, metrics: &MetricNames<'_>) -> Option<DiscoveryFailure> {
    let semantics: &SemanticModel = &model.semantics.model;
    let declared: &[(String, Option<String>)] = &model.semantics.columns;
    if !declared.is_empty() {
        for (column, reader) in read_columns(semantics) {
            if !declared
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(&column))
            {
                let site: Site<'_> = (&model.path, header_position(model, &column));
                let problem: Unresolved = (
                    format!(
                        "names column '{column}', which model '{}' does not declare",
                        model.name
                    ),
                    Some(
                        "declare it in columns (...), or give the dimension or metric an expr"
                            .to_owned(),
                    ),
                );
                return Some(failure(site, &format!("semantic {reader}"), problem));
            }
        }
    }
    for metric in &semantics.metrics {
        let read: Vec<String> = match &metric.kind {
            MetricKind::Aggregation { .. } => Vec::new(),
            MetricKind::Derived { expr } => read_names(expr),
            MetricKind::Offset { metric, .. } => vec![metric.clone()],
        };
        for name in read {
            if let Some(problem) = metrics.unresolved(&name, Some(&model.name)) {
                let site: Site<'_> = (&model.path, header_position(model, &metric.name));
                return Some(failure(
                    site,
                    &format!("semantic metric '{}'", metric.name),
                    problem,
                ));
            }
        }
    }
    None
}

/// The dimensions a semantic file's metric reads by name: its grain and the filters a stage drops.
fn metric_dimensions(entry: &MetricEntry) -> Vec<String> {
    let mut read: Vec<String> = Vec::new();
    if let Some(grain) = &entry.grain {
        for list in [&grain.keep_only, &grain.exclude, &grain.include] {
            read.extend(list.iter().flatten().cloned());
        }
    }
    if let Some(FilterEntry::Stage(stage)) = &entry.filter {
        read.extend(stage.drop.iter().flatten().cloned());
    }
    read
}

/// The first problem in one semantic file metric.
fn file_metric_problem(
    declared: &Declared<MetricEntry>,
    (metrics, dimensions): (&MetricNames<'_>, &DimensionNames<'_>),
) -> Option<DiscoveryFailure> {
    let entry: &MetricEntry = &declared.entry;
    let site: Site<'_> = (&declared.path, declared.position);
    let what: String = format!("metric '{}'", declared.name);
    let mut read: Vec<String> = entry.metric.iter().cloned().collect();
    if entry.agg.is_none() {
        read.extend(entry.expr.iter().flat_map(|expr| read_names(expr)));
    }
    for name in read {
        if let Some(problem) = metrics.unresolved(&name, None) {
            return Some(failure(site, &what, problem));
        }
    }
    metric_dimensions(entry)
        .iter()
        .find_map(|reference| dimensions.unresolved(reference))
        .map(|problem| failure(site, &what, problem))
}

/// The first problem in one semantic view.
fn view_problem(
    declared: &Declared<ViewEntry>,
    (metrics, dimensions): (&MetricNames<'_>, &DimensionNames<'_>),
) -> Option<DiscoveryFailure> {
    let site: Site<'_> = (&declared.path, declared.position);
    let what: String = format!("semantic_view '{}'", declared.name);
    let metric: Option<Unresolved> = declared
        .entry
        .metrics
        .iter()
        .find_map(|reference| metrics.unresolved(reference, None));
    metric
        .or_else(|| {
            declared
                .entry
                .dimensions
                .iter()
                .find_map(|reference| dimensions.unresolved(reference))
        })
        .map(|problem| failure(site, &what, problem))
}

/// Why the time spine names no model or column the project declares.
fn spine_problem(spine: &TimeSpineSetting, project_models: &[String]) -> Option<DiscoveryFailure> {
    let site: Site<'_> = (&spine.site.0, spine.site.1);
    if !project_models.contains(&spine.model) {
        let problem: Unresolved = (
            format!(
                "names model '{}', which the project does not declare",
                spine.model
            ),
            Some("name the model of one row per period, such as dim_dates".to_owned()),
        );
        return Some(failure(site, "semantic.time_spine", problem));
    }
    let declared: bool = spine.declared_columns.is_empty()
        || spine
            .declared_columns
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&spine.column));
    (!declared).then(|| {
        let problem: Unresolved = (
            format!(
                "names column '{}', which model '{}' does not declare",
                spine.column, spine.model
            ),
            None,
        );
        failure(site, "semantic.time_spine", problem)
    })
}

/// Refuse the first semantic reference to a column, metric, dimension or model the project does not declare.
pub fn check_semantic_layer(
    models: &[LayerModel],
    files: &SemanticFiles,
    (spine, project_models): (Option<&TimeSpineSetting>, &[String]),
) -> Result<(), DiscoveryFailure> {
    let metrics = MetricNames { models, files };
    let dimensions = DimensionNames { models };
    let names = (&metrics, &dimensions);
    let problem: Option<DiscoveryFailure> = models
        .iter()
        .find_map(|model| header_problem(model, &metrics))
        .or_else(|| {
            files
                .metrics
                .iter()
                .find_map(|declared| file_metric_problem(declared, names))
        })
        .or_else(|| {
            files
                .views
                .iter()
                .find_map(|declared| view_problem(declared, names))
        })
        .or_else(|| spine.and_then(|spine| spine_problem(spine, project_models)));
    problem.map_or(Ok(()), Err)
}
