//! One `target/semantic.json` document: a model header's semantic model, or a semantic file as written.

use serde_json::{Map, Value, json};
use sqlbuild_model_config::semantic_layer::models::{
    EntityKind, MetricKind, SemanticEntity, SemanticMetric, SemanticModel,
};

use crate::semantic_layer::_helpers::dimensions::target_model;
use crate::semantic_layer::constants::DEFAULT_GRANULARITY;
use crate::semantic_layer::models::LayerModel;

/// `key` set to `value` in `object` when there is one.
fn put(object: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        object.insert(key.to_owned(), value);
    }
}

/// How a semantic file names `kind`.
fn kind_name(kind: EntityKind) -> &'static str {
    match kind {
        EntityKind::Primary => "primary",
        EntityKind::Foreign => "foreign",
        EntityKind::Natural => "natural",
    }
}

/// One entity as a semantic file writes it; `references` only when its name is not its target's.
fn entity(entity: &SemanticEntity) -> Value {
    let mut object: Map<String, Value> = Map::new();
    object.insert("type".to_owned(), json!(kind_name(entity.kind)));
    let expr: Value = match entity.columns.as_slice() {
        [column] => json!(column),
        columns => json!(columns),
    };
    object.insert("expr".to_owned(), expr);
    let target: Option<String> = target_model(entity).filter(|target| *target != entity.name);
    put(&mut object, "references", target.map(Value::String));
    Value::Object(object)
}

/// One metric as a semantic file writes it.
fn metric(metric: &SemanticMetric) -> Value {
    let mut object: Map<String, Value> = Map::new();
    match &metric.kind {
        MetricKind::Aggregation { agg, expr } => {
            object.insert("agg".to_owned(), json!(agg));
            object.insert("expr".to_owned(), json!(expr));
        }
        MetricKind::Derived { expr } => {
            object.insert("expr".to_owned(), json!(expr));
        }
        MetricKind::Offset { metric, time_shift } => {
            object.insert("metric".to_owned(), json!(metric));
            object.insert("time_shift".to_owned(), json!(time_shift));
        }
    }
    put(
        &mut object,
        "filter",
        metric.filter.clone().map(Value::String),
    );
    put(
        &mut object,
        "description",
        metric.description.clone().map(Value::String),
    );
    Value::Object(object)
}

/// The dimensions of `semantics`, then each time column it reads that it does not list: its default time dimension and validity columns.
fn dimensions(
    semantics: &SemanticModel,
    validity: Option<&(String, String)>,
) -> Map<String, Value> {
    let mut object: Map<String, Value> = Map::new();
    for dimension in &semantics.dimensions {
        let mut entry: Map<String, Value> = Map::new();
        put(
            &mut entry,
            "expr",
            dimension.expr.clone().map(Value::String),
        );
        put(
            &mut entry,
            "description",
            dimension.description.clone().map(Value::String),
        );
        object.insert(dimension.name.clone(), Value::Object(entry));
    }
    let time = semantics.default_time_dimension.as_ref();
    let granularity: &str = time
        .and_then(|time| time.granularity.as_deref())
        .unwrap_or(DEFAULT_GRANULARITY);
    let validity_columns = validity.into_iter().flat_map(|(start, end)| [start, end]);
    for column in time
        .map(|time| &time.column)
        .into_iter()
        .chain(validity_columns)
    {
        if !object.contains_key(column) {
            let entry: Value = json!({ "type": "time", "granularity": granularity });
            object.insert(column.clone(), entry);
        }
    }
    object
}

/// The document of a model whose header declares semantics, its relation being `relation`.
pub(crate) fn model_document(model: &LayerModel, relation: &str) -> Value {
    let semantics: &SemanticModel = &model.semantics.model;
    let validity: Option<&(String, String)> = semantics
        .entities
        .iter()
        .find_map(|entity| entity.validity.as_ref());
    let mut object: Map<String, Value> = Map::new();
    object.insert("relation".to_owned(), json!(relation));
    put(
        &mut object,
        "description",
        model.semantics.description.clone().map(Value::String),
    );
    let time: Option<Value> = semantics
        .default_time_dimension
        .as_ref()
        .map(|time| json!(time.column));
    put(&mut object, "default_time_dimension", time);
    let validity_value = validity.map(|(start, end)| json!({ "start": start, "end": end }));
    put(&mut object, "validity", validity_value);
    let columns: Map<String, Value> = model
        .semantics
        .columns
        .iter()
        .filter_map(|(name, column_type)| Some((name.clone(), json!(column_type.as_ref()?))))
        .collect();
    put(
        &mut object,
        "columns",
        (!columns.is_empty()).then_some(Value::Object(columns)),
    );
    let entities: Map<String, Value> = semantics
        .entities
        .iter()
        .map(|declared| (declared.name.clone(), entity(declared)))
        .collect();
    object.insert("entities".to_owned(), Value::Object(entities));
    object.insert(
        "dimensions".to_owned(),
        Value::Object(dimensions(semantics, validity)),
    );
    let metrics: Map<String, Value> = semantics
        .metrics
        .iter()
        .map(|declared| (declared.name.clone(), metric(declared)))
        .collect();
    put(
        &mut object,
        "metrics",
        (!metrics.is_empty()).then_some(Value::Object(metrics)),
    );
    json!({ "path": model.path, "semantic_model": { model.name.clone(): object } })
}

/// The document of the semantic file at `path`, its tables as written; `None` when its TOML does not parse, which discovery already refused.
pub(crate) fn file_document(path: &str, text: &str) -> Option<Value> {
    let Ok(Value::Object(tables)) = toml::from_str::<Value>(text) else {
        return None;
    };
    let mut object: Map<String, Value> = Map::new();
    object.insert("path".to_owned(), json!(path));
    object.extend(tables);
    Some(Value::Object(object))
}
