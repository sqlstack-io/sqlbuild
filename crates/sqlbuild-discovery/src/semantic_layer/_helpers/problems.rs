//! The first problem in each part of the semantic layer: a model header, a semantic file metric or view, and the time spine.

use sqlbuild_model_config::semantic_layer::models::{MetricKind, SemanticModel};

use crate::_helpers::file_positions::positioned_failure;
use crate::models::{DiscoveryFailure, FailureKind};
use crate::semantic_files::models::{Declared, FilterEntry, MetricEntry, ViewEntry};
use crate::semantic_layer::_helpers::dimensions::DimensionNames;
use crate::semantic_layer::_helpers::expressions::read_names;
use crate::semantic_layer::_helpers::metrics::{MetricNames, Unresolved};
use crate::semantic_layer::_helpers::positions::header_position;
use crate::semantic_layer::constants::SQL_WORDS;
use crate::semantic_layer::models::{LayerModel, TimeSpineSetting};
use crate::semantic_layer::types::Site;
use dagnet_project::orchestration_files::errors::FileError;

/// `D013` at `site` for `what`'s problem.
pub(crate) fn failure(
    (path, at): Site<'_>,
    what: &str,
    (message, help): Unresolved,
) -> DiscoveryFailure {
    let error = FileError {
        message: format!("{what} {message}"),
        position: at,
        help,
    };
    positioned_failure(FailureKind::Declaration, path, error)
}

/// Whether `expr` is one bare column name.
pub(crate) fn is_column(expr: &str) -> bool {
    let named: bool = expr.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && expr.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    named && !SQL_WORDS.contains(&expr.to_ascii_lowercase().as_str())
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
pub(crate) fn header_problem(
    model: &LayerModel,
    metrics: &MetricNames<'_>,
) -> Option<DiscoveryFailure> {
    let semantics: &SemanticModel = &model.semantics.model;
    let declared: &[(String, Option<String>)] = &model.semantics.columns;
    if !declared.is_empty() && !model.schema_bound {
        for (column, reader) in read_columns(semantics) {
            if !declared
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(&column))
            {
                let site: Site<'_> = (
                    &model.path,
                    header_position(&model.contents, &column, false),
                );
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
                let site: Site<'_> = (
                    &model.path,
                    header_position(&model.contents, &metric.name, true),
                );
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
pub(crate) fn metric_dimensions(entry: &MetricEntry) -> Vec<String> {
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
pub(crate) fn file_metric_problem(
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
pub(crate) fn view_problem(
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
pub(crate) fn spine_problem(
    spine: &TimeSpineSetting,
    project_models: &[String],
) -> Option<DiscoveryFailure> {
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
