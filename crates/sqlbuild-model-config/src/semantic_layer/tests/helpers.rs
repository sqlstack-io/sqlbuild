use crate::errors::ConfigError;
use crate::header_metadata::models::{DeclaredKeys, ForeignKey};
use crate::semantic_layer::main::semantic_model::semantic_model;
use crate::semantic_layer::models::{SemanticEntity, SemanticMetric, SemanticModel, SnapshotNodes};
use crate::tests::test_types::Value;

/// The model file path the errors name.
pub(super) const MODEL_PATH: &str = "/project/models/fct_orders.sql";

/// A mapping from string keys.
pub(super) fn map(entries: &[(&'static str, Value)]) -> Value {
    Value::Map(
        entries
            .iter()
            .map(|(key, value)| (Value::Str(key), value.clone()))
            .collect(),
    )
}

/// A list of strings.
pub(super) fn names(items: &[&'static str]) -> Value {
    Value::List(items.iter().map(|item| Value::Str(item)).collect())
}

/// Declared keys from a primary key and `(columns, to, fields)` foreign keys.
pub(super) fn keys(primary: &[&str], foreign: &[(&[&str], &str, &[&str])]) -> DeclaredKeys {
    let owned = |items: &[&str]| items.iter().map(|item| (*item).to_owned()).collect();
    DeclaredKeys {
        primary: owned(primary),
        foreign: foreign
            .iter()
            .map(|(columns, to, fields)| ForeignKey {
                columns: owned(columns),
                to: (*to).to_owned(),
                fields: owned(fields),
            })
            .collect(),
    }
}

/// Snapshot settings that are all unset, as on a table model.
pub(super) fn no_snapshot() -> [Value; 4] {
    [Value::Null, Value::Null, Value::Null, Value::Null]
}

/// The declarations `semantic_model` gives as one line, or its error and help.
pub(super) fn semantic_summary(
    model: &str,
    semantic: &Value,
    keys: &DeclaredKeys,
    snapshot: &[Value; 4],
) -> String {
    let [materialized, unique_key, valid_from_column, valid_to_column] = snapshot;
    let nodes = SnapshotNodes {
        materialized,
        unique_key,
        valid_from_column,
        valid_to_column,
    };
    semantic_model(semantic, keys, nodes, (MODEL_PATH, model)).map_or_else(
        |error: ConfigError| format!("{} | {}", error.message, error.help.unwrap_or_default()),
        |parsed| parsed.map_or_else(|| "none".to_owned(), |parsed| model_summary(&parsed)),
    )
}

fn model_summary(model: &SemanticModel) -> String {
    let time: String = model
        .default_time_dimension
        .as_ref()
        .map_or_else(String::new, |time| {
            format!(
                "{}/{}",
                time.column,
                time.granularity.as_deref().unwrap_or("-")
            )
        });
    let dimensions: Vec<String> = model
        .dimensions
        .iter()
        .map(|dimension| {
            format!(
                "{}{}",
                dimension.name,
                dimension
                    .expr
                    .as_deref()
                    .map_or_else(String::new, |expr| format!("={expr}"))
            )
        })
        .collect();
    let metrics: Vec<String> = model.metrics.iter().map(metric_summary).collect();
    let entities: Vec<String> = model.entities.iter().map(entity_summary).collect();
    format!(
        "time={time}; dims={}; metrics={}; entities={}",
        dimensions.join(","),
        metrics.join(","),
        entities.join(",")
    )
}

fn metric_summary(metric: &SemanticMetric) -> String {
    let filter: String = metric
        .filter
        .as_deref()
        .map_or_else(String::new, |filter| format!("[{filter}]"));
    format!("{}:{:?}{filter}", metric.name, metric.kind)
}

fn entity_summary(entity: &SemanticEntity) -> String {
    let kind: String = format!("{:?}", entity.kind).to_lowercase();
    let target: String = entity
        .target
        .as_ref()
        .map_or_else(String::new, |(to, fields)| {
            format!("->{to}({})", fields.join("+"))
        });
    let validity: String = entity
        .validity
        .as_ref()
        .map_or_else(String::new, |(from, to)| format!("[{from},{to})"));
    format!(
        "{}:{kind}({}){target}{validity}",
        entity.name,
        entity.columns.join("+")
    )
}
