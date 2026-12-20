//! The first dimension or filter name of a semantic view or file metric that a model of its metrics can't join to.

use crate::models::DiscoveryFailure;
use crate::semantic_files::models::{Declared, FilterEntry, MetricEntry, OneOrMany, ViewEntry};
use crate::semantic_layer::_helpers::dimensions::DimensionNames;
use crate::semantic_layer::_helpers::filters::filter_names;
use crate::semantic_layer::_helpers::metrics::{MetricNames, Unresolved};
use crate::semantic_layer::_helpers::problems::{failure, metric_dimensions};
use crate::semantic_layer::constants::PATH_SEPARATOR;
use crate::semantic_layer::types::Site;

/// The dimension path `name` reads, such as `dim_users__props` for `dim_users__props.tier`, or `None` for a word with no `__`.
fn dimension_path(name: &str) -> Option<String> {
    let at: usize = name.find(PATH_SEPARATOR)?;
    let path: &str = match name[at..].find('.') {
        Some(dot) => &name[..at + dot],
        None => name,
    };
    Some(path.to_owned())
}

/// Why a dimension path such as `dim_users__country` that `condition` reads names no dimension, or one `homes` can't join to; other words may be SQL and are left to the warehouse.
fn condition_problem(
    condition: &str,
    dimensions: &DimensionNames<'_>,
    homes: Option<&[String]>,
) -> Option<Unresolved> {
    let paths: Vec<String> = filter_names(condition)
        .iter()
        .filter_map(|name| dimension_path(name))
        .collect();
    paths.iter().find_map(|name| {
        dimensions
            .unresolved(name)
            .or_else(|| homes.and_then(|homes| dimensions.reach_problem(name, homes)))
    })
}

/// The models of every metric in `references`, or `None` when any can't be told.
fn all_homes(metrics: &MetricNames<'_>, references: &[String]) -> Option<Vec<String>> {
    let mut homes: Vec<String> = Vec::new();
    for reference in references {
        homes.extend(metrics.homes(reference, None)?);
    }
    homes.sort();
    homes.dedup();
    Some(homes)
}

/// The first problem joining a semantic view's dimensions and filters to the models of its metrics.
pub(crate) fn view_reach_problem(
    declared: &Declared<ViewEntry>,
    (metrics, dimensions): (&MetricNames<'_>, &DimensionNames<'_>),
) -> Option<DiscoveryFailure> {
    let site: Site<'_> = (&declared.path, declared.position);
    let entry: &ViewEntry = &declared.entry;
    let homes: Option<Vec<String>> = all_homes(metrics, &entry.metrics);
    let dimension: Option<Unresolved> = homes.as_deref().and_then(|homes| {
        entry
            .dimensions
            .iter()
            .find_map(|reference| dimensions.reach_problem(reference, homes))
    });
    if let Some(problem) = dimension {
        return Some(failure(
            site,
            &format!("semantic_view '{}'", declared.name),
            problem,
        ));
    }
    entry
        .default_filters
        .iter()
        .map(|condition| ("default_filters", condition))
        .chain(entry.rls.iter().map(|condition| ("rls", condition)))
        .find_map(|(key, condition)| {
            let problem: Unresolved = condition_problem(condition, dimensions, homes.as_deref())?;
            let what: String = format!("semantic_view '{}' {key} \"{condition}\"", declared.name);
            Some(failure(site, &what, problem))
        })
}

/// The conditions a file metric's filter adds on dimensions: its own when it reads another metric, and those a stage replaces or extends with.
fn metric_conditions(entry: &MetricEntry) -> Vec<&String> {
    match &entry.filter {
        Some(FilterEntry::Rows(OneOrMany::One(condition))) if entry.agg.is_none() => {
            vec![condition]
        }
        Some(FilterEntry::Rows(OneOrMany::Many(conditions))) if entry.agg.is_none() => {
            conditions.iter().collect()
        }
        Some(FilterEntry::Stage(stage)) => [&stage.replace, &stage.extend]
            .into_iter()
            .flatten()
            .flatten()
            .collect(),
        _ => Vec::new(),
    }
}

/// The first problem joining a semantic file metric's grain and filters to the models of the metrics it reads.
pub(crate) fn file_metric_reach_problem(
    declared: &Declared<MetricEntry>,
    (metrics, dimensions): (&MetricNames<'_>, &DimensionNames<'_>),
) -> Option<DiscoveryFailure> {
    let site: Site<'_> = (&declared.path, declared.position);
    let what: String = format!("metric '{}'", declared.name);
    let homes: Option<Vec<String>> = metrics.homes(&declared.name, None);
    let dimension: Option<Unresolved> = homes.as_deref().and_then(|homes| {
        metric_dimensions(&declared.entry)
            .iter()
            .find_map(|reference| dimensions.reach_problem(reference, homes))
    });
    if let Some(problem) = dimension {
        return Some(failure(site, &what, problem));
    }
    metric_conditions(&declared.entry)
        .into_iter()
        .find_map(|condition| {
            let problem: Unresolved = condition_problem(condition, dimensions, homes.as_deref())?;
            Some(failure(
                site,
                &format!("{what} filter \"{condition}\""),
                problem,
            ))
        })
}
