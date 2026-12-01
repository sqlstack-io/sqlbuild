//! The warning of an incremental model whose existing table keeps an outdated physical layout.

use std::collections::BTreeSet;

use serde_json::{Map, Value};
use sqlbuild_model_config::model_validation::constants::{
    CLICKHOUSE_LAYOUT_BLOCK, CLICKHOUSE_LAYOUT_FIELDS,
};

use crate::planner_strategy::constants::{
    METADATA_CONFIG_MEMBER, PHYSICAL_LAYOUT_PENDING_WARNING_CODE,
};
use crate::planner_strategy::models::{MaterializationType, WarningRow, WarningSeverity};

/// The warning of changed fields of the applied layout block on an incremental table the plan
/// does not recreate.
pub fn physical_layout_warning(
    model_name: &str,
    (materialization, table_recreated): (MaterializationType, bool),
    applied_block: Option<&str>,
    (previous_metadata_json, current_metadata_json): (Option<&str>, Option<&str>),
) -> Option<WarningRow> {
    if materialization != MaterializationType::Incremental || table_recreated {
        return None;
    }
    let block: &str = applied_block?;
    let previous: Value = config(previous_metadata_json?)?;
    let current: Value = config(current_metadata_json?)?;
    let changed: Vec<String> = changed_fields(block, (&previous, &current));
    if changed.is_empty() {
        return None;
    }
    Some(WarningRow {
        severity: WarningSeverity::Warning,
        message: format!(
            "{model_name}: {} changed, but the existing table keeps its old physical layout; \
             a full refresh (`sqb build {model_name} --full-refresh`) rebuilds it with the new \
             layout",
            changed.join(", ")
        ),
        code: Some(PHYSICAL_LAYOUT_PENDING_WARNING_CODE),
    })
}

/// The recorded config, or none for metadata that is not a JSON object with one.
fn config(metadata_json: &str) -> Option<Value> {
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

/// A recorded config's fields of one layout block.
///
/// Builds recorded before layout blocks kept ClickHouse's fields at the top of the config; they
/// read as its `clickhouse` block, so upgrading alone reports no change.
fn block_fields(block: &str, config: &Value) -> Map<String, Value> {
    if let Some(fields) = config.get(block).and_then(Value::as_object) {
        return fields.clone();
    }
    if block != CLICKHOUSE_LAYOUT_BLOCK {
        return Map::new();
    }
    CLICKHOUSE_LAYOUT_FIELDS
        .into_iter()
        .filter_map(|field| Some((field.to_owned(), config.get(field)?.clone())))
        .collect()
}
