//! The plan rows of a model's table layout blocks, and their fields in recorded version metadata.

use std::collections::BTreeSet;

use serde_json::{Map, Value};
use sqlbuild_model_config::model_validation::constants::{
    CLICKHOUSE_LAYOUT_BLOCK, CLICKHOUSE_LAYOUT_FIELDS,
};

use sqlbuild_core::constants::TABLE_LAYOUT_NOTE_CODE;

use crate::planner_strategy::constants::{
    METADATA_CONFIG_MEMBER, PHYSICAL_LAYOUT_PENDING_WARNING_CODE,
};
use crate::planner_strategy::models::{MaterializationType, WarningRow, WarningSeverity};

/// The recorded config, or none for metadata that is not a JSON object with one.
fn recorded_config(metadata_json: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(metadata_json) {
        Ok(mut metadata) => Some(metadata.get_mut(METADATA_CONFIG_MEMBER)?.take()),
        Err(_) => None,
    }
}

/// The `block.field` names whose values differ between two recorded configs' layout block.
fn changed_fields(block: &str, (previous, current): (&Value, &Value)) -> Vec<String> {
    let (previous, current) = (block_fields(block, previous), block_fields(block, current));
    previous
        .keys()
        .chain(current.keys())
        .collect::<BTreeSet<&String>>()
        .into_iter()
        .filter(|field| previous.get(*field) != current.get(*field))
        .map(|field| format!("{block}.{field}"))
        .collect()
}

/// A recorded config's fields of one layout block; version identity records ClickHouse's at the top level.
fn block_fields(block: &str, config: &Value) -> Map<String, Value> {
    if block != CLICKHOUSE_LAYOUT_BLOCK {
        return config
            .get(block)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
    }
    CLICKHOUSE_LAYOUT_FIELDS
        .into_iter()
        .filter_map(|field| Some((field.to_owned(), config.get(field)?.clone())))
        .collect()
}

/// The note of a model with layout blocks: the one its adapter applies, and the others it does not.
pub(crate) fn layout_block_note(
    applied_block: Option<&str>,
    present_blocks: &[&str],
) -> Option<WarningRow> {
    if present_blocks.is_empty() {
        return None;
    }
    let applied: Option<&str> = applied_block.filter(|block| present_blocks.contains(block));
    let others: Vec<String> = present_blocks
        .iter()
        .filter(|block| Some(**block) != applied)
        .map(|block| format!("{block} (...)"))
        .collect();
    let applies: String = match applied {
        Some(block) => format!("applies its {block} (...) table layout"),
        None => "applies no table layout".to_owned(),
    };
    let message: String = match others.as_slice() {
        [] => applies,
        [other] => format!("{applies}; {other} is for another adapter and not applied"),
        _ => format!(
            "{applies}; {} are for other adapters and not applied",
            others.join(", ")
        ),
    };
    Some(WarningRow {
        severity: WarningSeverity::Info,
        message,
        code: Some(TABLE_LAYOUT_NOTE_CODE),
    })
}

/// The warning of an incremental or snapshot table the plan keeps whose applied layout block changed.
pub(crate) fn physical_layout_warning(
    model_name: &str,
    (materialization, table_recreated): (MaterializationType, bool),
    applied_block: Option<&str>,
    (previous_metadata_json, current_metadata_json): (Option<&str>, Option<&str>),
) -> Option<WarningRow> {
    let loss: &str = match materialization {
        MaterializationType::Incremental => "drops rows its sources no longer hold",
        MaterializationType::Snapshot => "loses the history it recorded",
        _ => return None,
    };
    if table_recreated {
        return None;
    }
    let block: &str = applied_block?;
    let previous: Value = recorded_config(previous_metadata_json?)?;
    let current: Value = recorded_config(current_metadata_json?)?;
    let changed: Vec<String> = changed_fields(block, (&previous, &current));
    if changed.is_empty() {
        return None;
    }
    Some(WarningRow {
        severity: WarningSeverity::Warning,
        message: format!(
            "{model_name}: {} changed, but the existing table keeps its old physical layout; \
             a full refresh (`sqb build --select {model_name} --full-refresh`) applies the new layout by \
             rebuilding it from the model's query, which {loss}",
            changed.join(", ")
        ),
        code: Some(PHYSICAL_LAYOUT_PENDING_WARNING_CODE),
    })
}
