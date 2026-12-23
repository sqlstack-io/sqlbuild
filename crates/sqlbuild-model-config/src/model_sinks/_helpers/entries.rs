//! One `sinks` entry: the sink it names, the targets it lists and whether a full refresh reaches it.

use crate::errors::ConfigError;
use crate::model_sinks::constants::{
    MODEL_SINKS_KEY, SINK_CURSOR_COLUMN_KEY, SINK_FULL_REFRESH_KEY, SINK_RESERVED_KEYS,
    SINK_TABLE_KEY, SINK_TARGETS_KEY, SINK_TO_KEY, SINK_WRITE_STRATEGY_KEY,
    WINDOWED_WRITE_STRATEGY,
};
use crate::model_sinks::models::ModelSinkEntry;
use crate::types::{AuthoredNode, NodeKind};

/// The error for a `sinks` value that isn't a list of entries.
pub(crate) fn shape_error(model: &str) -> ConfigError {
    ConfigError::compile(format!(
        "model '{model}': {MODEL_SINKS_KEY} must be a list of sink entries such as \
         {MODEL_SINKS_KEY} ((to serving, table orders_summary, write_strategy replace))"
    ))
}

/// The sink `entry` names with `to`, the targets it lists, its `full_refresh`, true unless set false, and whether a cursor window bounds it.
pub(crate) fn sink_entry<N: AuthoredNode>(
    model: &str,
    entry: &N,
) -> Result<ModelSinkEntry, ConfigError> {
    if entry.kind() != NodeKind::Map {
        return Err(shape_error(model));
    }
    let mut sink: Option<String> = None;
    let mut listed: Option<N> = None;
    let mut full_refresh: Option<N> = None;
    let mut table_is_text: bool = true;
    let mut reserved: Option<&str> = None;
    let (mut cursor, mut windowed_strategy): (bool, bool) = (false, false);
    for (key, value) in entry.entries() {
        if key.is_text(SINK_TO_KEY) {
            sink = value.text().filter(|name| !name.trim().is_empty());
        } else if key.is_text(SINK_TARGETS_KEY) && value.kind() != NodeKind::Null {
            listed = Some(value);
        } else if key.is_text(SINK_FULL_REFRESH_KEY) {
            full_refresh = Some(value);
        } else if key.is_text(SINK_TABLE_KEY) {
            table_is_text = value.text().is_some_and(|table| !table.trim().is_empty());
        } else if key.is_text(SINK_CURSOR_COLUMN_KEY) {
            cursor = value.kind() != NodeKind::Null;
        } else if key.is_text(SINK_WRITE_STRATEGY_KEY) {
            windowed_strategy = value.is_text(WINDOWED_WRITE_STRATEGY);
        } else if let Some(found) = SINK_RESERVED_KEYS.iter().find(|name| key.is_text(name)) {
            reserved = reserved.or(Some(found));
        }
    }
    let Some(sink) = sink else {
        return Err(ConfigError::compile(format!(
            "model '{model}': each {MODEL_SINKS_KEY} entry names its sink with `{SINK_TO_KEY} <sink>`"
        )));
    };
    if let Some(key) = reserved {
        return Err(ConfigError::compile(format!(
            "model '{model}': sink '{sink}': a {MODEL_SINKS_KEY} entry can't set {key}; a sink \
             delivers the model's rows, so name the table it writes with `{SINK_TABLE_KEY} <table>`"
        )));
    }
    if !table_is_text {
        return Err(ConfigError::compile(format!(
            "model '{model}': sink '{sink}': {SINK_TABLE_KEY} must be a table name"
        )));
    }
    let full_refresh: bool = match full_refresh.map(|value| value.kind()) {
        None => true,
        Some(NodeKind::Bool(flag)) => flag,
        Some(_) => {
            return Err(ConfigError::compile(format!(
                "model '{model}': sink '{sink}': {SINK_FULL_REFRESH_KEY} must be true or false"
            )));
        }
    };
    Ok(ModelSinkEntry {
        targets: listed_targets(model, &sink, listed.as_ref())?,
        sink,
        full_refresh,
        windowed: cursor && windowed_strategy,
    })
}

/// The target names a sink entry's `targets` lists, `None` without one; an empty or malformed list is refused.
fn listed_targets<N: AuthoredNode>(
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
