//! Reading a `semantic (...)` block's dimensions, metrics, time dimension and entity names.

use crate::errors::ConfigError;
use crate::semantic_layer::_helpers::text::{Site, non_blank_text};
use crate::semantic_layer::constants::{
    AGGREGATIONS, DEFAULT_TIME_DIMENSION_KEY, DIMENSION_KEYS, DIMENSIONS_KEY, ENTITIES_KEY,
    ENTITY_KEYS, GRANULARITY_KEY, METRIC_KEYS, METRICS_KEY, SEMANTIC_KEYS,
};
use crate::semantic_layer::models::{
    MetricKind, SemanticDimension, SemanticMetric, SemanticModel, TimeDimension,
};
use crate::types::{AuthoredNode, NodeKind};
use sqlbuild_core::constants::SEMANTIC_GRANULARITIES;

/// A role name and the foreign key columns it names.
pub(crate) type EntityName = (String, Vec<String>);

/// The block's declarations without entities, and the entity names it sets.
pub(crate) fn parsed_block<N: AuthoredNode>(
    semantic: &N,
    site: Site<'_>,
) -> Result<(SemanticModel, Vec<EntityName>), ConfigError> {
    let entries: Vec<(String, N)> = options(semantic, site, "block", &SEMANTIC_KEYS)?;
    let value = |key: &str| {
        entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, node)| node)
    };
    let model = SemanticModel {
        default_time_dimension: value(DEFAULT_TIME_DIMENSION_KEY)
            .map(|node| time_dimension(node, site))
            .transpose()?,
        dimensions: value(DIMENSIONS_KEY)
            .map_or_else(|| Ok(Vec::new()), |node| dimensions(node, site))?,
        metrics: value(METRICS_KEY).map_or_else(|| Ok(Vec::new()), |node| metrics(node, site))?,
        entities: Vec::new(),
    };
    let names: Vec<EntityName> =
        value(ENTITIES_KEY).map_or_else(|| Ok(Vec::new()), |node| entity_names(node, site))?;
    Ok((model, names))
}

/// A mapping's entries by key, refusing a value that is not a mapping and keys outside `allowed`.
fn options<N: AuthoredNode>(
    node: &N,
    site: Site<'_>,
    what: &str,
    allowed: &[&str],
) -> Result<Vec<(String, N)>, ConfigError> {
    let entries: Vec<(String, N)> = named_entries(node, site, what)?;
    match entries
        .iter()
        .find(|(key, _)| !allowed.contains(&key.as_str()))
    {
        Some((key, _)) => Err(site
            .error(&format!("{what} has unsupported key '{key}'"))
            .with_help(format!("{what} accepts {}", allowed.join(", ")))),
        None => Ok(entries),
    }
}

/// A mapping's entries keyed by their text, refusing any other value.
fn named_entries<N: AuthoredNode>(
    node: &N,
    site: Site<'_>,
    what: &str,
) -> Result<Vec<(String, N)>, ConfigError> {
    if node.kind() != NodeKind::Map {
        return Err(site.error(&format!(
            "{what} must be a parenthesised list of 'name value' entries"
        )));
    }
    Ok(node
        .entries()
        .into_iter()
        .map(|(key, value)| (key.text().unwrap_or_else(|| key.python_str()), value))
        .collect())
}

/// The non-blank text of a value, telling the author to quote SQL that is not one word.
fn text<N: AuthoredNode>(node: &N, site: Site<'_>, what: &str) -> Result<String, ConfigError> {
    non_blank_text(node).ok_or_else(|| {
        site.error(&format!(
            "{what} must be a column name or a quoted SQL expression"
        ))
    })
}

/// `default_time_dimension <column>` or `default_time_dimension <column> (granularity <grain>)`.
fn time_dimension<N: AuthoredNode>(node: &N, site: Site<'_>) -> Result<TimeDimension, ConfigError> {
    let what = DEFAULT_TIME_DIMENSION_KEY;
    if node.kind() != NodeKind::Map {
        return Ok(TimeDimension {
            column: text(node, site, what)?,
            granularity: None,
        });
    }
    let entries: Vec<(String, N)> = named_entries(node, site, what)?;
    let [(column, settings)] = entries.as_slice() else {
        return Err(site.error(&format!("{what} must name one column")));
    };
    let settings: Vec<(String, N)> = options(settings, site, what, &[GRANULARITY_KEY])?;
    let granularity: Option<String> = settings
        .first()
        .map(|(_, grain)| text(grain, site, GRANULARITY_KEY))
        .transpose()?;
    match granularity.as_deref() {
        Some(grain) if !SEMANTIC_GRANULARITIES.contains(&grain) => Err(site
            .error(&format!("{what} has granularity '{grain}'"))
            .with_help(format!(
                "granularity is one of {}",
                SEMANTIC_GRANULARITIES.join(", ")
            ))),
        _ => Ok(TimeDimension {
            column: column.clone(),
            granularity,
        }),
    }
}

/// `dimensions [a, b]`, or `dimensions (name (expr "...", description "..."), ...)`.
fn dimensions<N: AuthoredNode>(
    node: &N,
    site: Site<'_>,
) -> Result<Vec<SemanticDimension>, ConfigError> {
    let parsed: Vec<SemanticDimension> = match node.kind() {
        NodeKind::List | NodeKind::Tuple => node
            .items()
            .iter()
            .map(|item| {
                Ok(SemanticDimension {
                    name: text(item, site, "a dimension")?,
                    expr: None,
                    description: None,
                })
            })
            .collect::<Result<_, ConfigError>>()?,
        _ => each_entry(node, site, DIMENSIONS_KEY, dimension)?,
    };
    let names: Vec<&str> = parsed
        .iter()
        .map(|dimension| dimension.name.as_str())
        .collect();
    match names
        .iter()
        .enumerate()
        .find(|(index, name)| names[..*index].contains(name))
    {
        Some((_, name)) => Err(site.error(&format!("dimensions repeat '{name}'"))),
        None => Ok(parsed),
    }
}

/// One dimension with settings.
fn dimension<N: AuthoredNode>(
    name: &str,
    settings: &N,
    site: Site<'_>,
) -> Result<SemanticDimension, ConfigError> {
    let what: String = format!("dimension '{name}'");
    let settings: Vec<(String, N)> = options(settings, site, &what, &DIMENSION_KEYS)?;
    let setting = |key: &str| {
        settings
            .iter()
            .find(|(setting, _)| setting == key)
            .map(|(_, node)| text(node, site, &format!("{what} {key}")))
            .transpose()
    };
    Ok(SemanticDimension {
        name: name.to_owned(),
        expr: setting(DIMENSION_KEYS[0])?,
        description: setting(DIMENSION_KEYS[1])?,
    })
}

/// `metrics (name (agg sum, expr amount), ...)`.
fn metrics<N: AuthoredNode>(node: &N, site: Site<'_>) -> Result<Vec<SemanticMetric>, ConfigError> {
    each_entry(node, site, METRICS_KEY, metric)
}

/// One metric: an aggregation, an expression over metrics, or a metric shifted in time.
fn metric<N: AuthoredNode>(
    name: &str,
    settings: &N,
    site: Site<'_>,
) -> Result<SemanticMetric, ConfigError> {
    let what: String = format!("metric '{name}'");
    let settings: Vec<(String, N)> = options(settings, site, &what, &METRIC_KEYS)?;
    let setting = |key: &str| {
        settings
            .iter()
            .find(|(setting, _)| setting == key)
            .map(|(_, node)| text(node, site, &format!("{what} {key}")))
            .transpose()
    };
    let kind: MetricKind = match (
        setting("agg")?,
        setting("expr")?,
        setting("metric")?,
        setting("time_shift")?,
    ) {
        (Some(agg), Some(expr), None, None) if AGGREGATIONS.contains(&agg.as_str()) => {
            MetricKind::Aggregation { agg, expr }
        }
        (Some(agg), Some(_), None, None) => {
            return Err(site
                .error(&format!("{what} has agg '{agg}'"))
                .with_help(format!("agg is one of {}", AGGREGATIONS.join(", "))));
        }
        (None, Some(expr), None, None) => MetricKind::Derived { expr },
        (None, None, Some(metric), Some(time_shift)) => MetricKind::Offset { metric, time_shift },
        _ => {
            return Err(site
                .error(&format!("{what} must set agg and expr, expr alone, or metric and time_shift"))
                .with_help(format!(
                    "for example {name} (agg sum, expr amount), {name} (expr \"revenue / orders\") or {name} (metric revenue, time_shift \"-1 year\")"
                )));
        }
    };
    Ok(SemanticMetric {
        name: name.to_owned(),
        kind,
        filter: setting("filter")?,
        description: setting("description")?,
    })
}

/// `entities (role (column c), role (columns [a, b]))`.
fn entity_names<N: AuthoredNode>(node: &N, site: Site<'_>) -> Result<Vec<EntityName>, ConfigError> {
    each_entry(node, site, ENTITIES_KEY, entity_name)
}

/// Each `name (settings)` entry of a mapping read by `read`, in order.
fn each_entry<N: AuthoredNode, T>(
    node: &N,
    site: Site<'_>,
    what: &str,
    read: fn(&str, &N, Site<'_>) -> Result<T, ConfigError>,
) -> Result<Vec<T>, ConfigError> {
    named_entries(node, site, what)?
        .iter()
        .map(|(name, settings)| read(name, settings, site))
        .collect()
}

/// One entity name and the foreign key columns it names.
fn entity_name<N: AuthoredNode>(
    name: &str,
    settings: &N,
    site: Site<'_>,
) -> Result<EntityName, ConfigError> {
    let what: String = format!("entity '{name}'");
    let settings: Vec<(String, N)> = options(settings, site, &what, &ENTITY_KEYS)?;
    let columns: Vec<String> = match settings.as_slice() {
        [(key, column)] if key == ENTITY_KEYS[0] => vec![text(column, site, &what)?],
        [(_, columns)] if matches!(columns.kind(), NodeKind::List | NodeKind::Tuple) => {
            texts(&columns.items(), site, &what)?
        }
        _ => {
            return Err(site.error(&format!(
                "{what} must set column <name> or columns [<name>, ...]"
            )));
        }
    };
    Ok((name.to_owned(), columns))
}

/// The text of each item, in order.
fn texts<N: AuthoredNode>(
    items: &[N],
    site: Site<'_>,
    what: &str,
) -> Result<Vec<String>, ConfigError> {
    items.iter().map(|item| text(item, site, what)).collect()
}
