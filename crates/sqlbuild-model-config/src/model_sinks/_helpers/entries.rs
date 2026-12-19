//! One `sinks` entry: the sink it names and the targets it lists.

use crate::errors::ConfigError;
use crate::model_sinks::constants::{MODEL_SINKS_KEY, SINK_TARGETS_KEY, SINK_TO_KEY};
use crate::types::{AuthoredNode, NodeKind};

/// The error for a `sinks` value that isn't a list of entries.
pub(crate) fn shape_error(model: &str) -> ConfigError {
    ConfigError::compile(format!(
        "model '{model}': {MODEL_SINKS_KEY} must be a list of sink entries such as \
         {MODEL_SINKS_KEY} ((to serving, table orders_summary))"
    ))
}

/// The sink `entry` names with `to`, and its `targets` value when it sets one.
pub(crate) fn entry_sink<N: AuthoredNode>(
    model: &str,
    entry: &N,
) -> Result<(String, Option<N>), ConfigError> {
    if entry.kind() != NodeKind::Map {
        return Err(shape_error(model));
    }
    let mut sink: Option<String> = None;
    let mut listed: Option<N> = None;
    for (key, value) in entry.entries() {
        if key.is_text(SINK_TO_KEY) {
            sink = value.text().filter(|name| !name.trim().is_empty());
        } else if key.is_text(SINK_TARGETS_KEY) && value.kind() != NodeKind::Null {
            listed = Some(value);
        }
    }
    let Some(sink) = sink else {
        return Err(ConfigError::compile(format!(
            "model '{model}': each {MODEL_SINKS_KEY} entry names its sink with `{SINK_TO_KEY} <sink>`"
        )));
    };
    Ok((sink, listed))
}

/// The target names a sink entry's `targets` lists, `None` without one; an empty or malformed list is refused.
pub(crate) fn listed_targets<N: AuthoredNode>(
    model: &str,
    sink: &str,
    listed: Option<&N>,
) -> Result<Option<Vec<String>>, ConfigError> {
    let Some(listed) = listed else {
        return Ok(None);
    };
    let invalid = || {
        ConfigError::compile(format!(
            "model '{model}': sink '{sink}': {SINK_TARGETS_KEY} must be a list of target names \
             such as {SINK_TARGETS_KEY} (prod)"
        ))
    };
    if !matches!(listed.kind(), NodeKind::List | NodeKind::Tuple) {
        return Err(invalid());
    }
    let mut names: Vec<String> = Vec::new();
    for item in listed.items() {
        names.push(item.text().ok_or_else(invalid)?);
    }
    if names.is_empty() {
        return Err(ConfigError::compile(format!(
            "model '{model}': sink '{sink}': {SINK_TARGETS_KEY} must not be empty"
        )));
    }
    Ok(Some(names))
}
