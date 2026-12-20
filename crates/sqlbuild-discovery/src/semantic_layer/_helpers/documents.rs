//! One `target/semantic.json` document: a model header's semantic model, or a semantic file as written.

use serde_json::{Map, Value, json};
use sqlbuild_model_config::semantic_layer::models::{
    EntityKind, MetricKind, SemanticEntity, SemanticMetric, SemanticModel,
};

use crate::semantic_layer::_helpers::dimensions::target_model;
use crate::semantic_layer::constants::{DEFAULT_GRANULARITY, VALIDITY_COLUMN_TYPE};
use crate::semantic_layer::models::LayerModel;

/// The object of `entries` in order, leaving out each entry without a value.
fn object(entries: Vec<(&str, Option<Value>)>) -> Map<String, Value> {
    entries
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), value?)))
        .collect()
}

/// `text` as a JSON string, when there is one.
fn text(text: Option<&String>) -> Option<Value> {
    text.map(|text| json!(text))
}

/// `map` as a JSON object, unless it is empty.
fn non_empty(map: Map<String, Value>) -> Option<Value> {
    (!map.is_empty()).then_some(Value::Object(map))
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
    let expr: Value = match entity.columns.as_slice() {
        [column] => json!(column),
        columns => json!(columns),
    };
    let target: Option<String> = target_model(entity).filter(|target| *target != entity.name);
    Value::Object(object(vec![
        ("type", Some(json!(kind_name(entity.kind)))),
        ("expr", Some(expr)),
        ("references", target.map(Value::String)),
    ]))
}

/// One metric as a semantic file writes it.
fn metric(metric: &SemanticMetric) -> Value {
    let mut entries: Vec<(&str, Option<Value>)> = match &metric.kind {
        MetricKind::Aggregation { agg, expr } => {
            vec![("agg", Some(json!(agg))), ("expr", Some(json!(expr)))]
        }
        MetricKind::Derived { expr } => vec![("expr", Some(json!(expr)))],
        MetricKind::Offset { metric, time_shift } => vec![
            ("metric", Some(json!(metric))),
            ("time_shift", Some(json!(time_shift))),
        ],
    };
    entries.push(("filter", text(metric.filter.as_ref())));
    entries.push(("description", text(metric.description.as_ref())));
    Value::Object(object(entries))
}

/// The dimensions of `semantics`, then each time column it reads that it does not list: its default time dimension and validity columns.
fn dimensions(
    semantics: &SemanticModel,
    validity: Option<&(String, String)>,
) -> Map<String, Value> {
    let mut listed: Map<String, Value> = semantics
        .dimensions
        .iter()
        .map(|dimension| {
            let entry: Map<String, Value> = object(vec![
                ("expr", text(dimension.expr.as_ref())),
                ("description", text(dimension.description.as_ref())),
            ]);
            (dimension.name.clone(), Value::Object(entry))
        })
        .collect();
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
        listed
            .entry(column.clone())
            .or_insert_with(|| json!({ "type": "time", "granularity": granularity }));
    }
    listed
}

/// The header's declared column types, with a snapshot's validity columns when it declares any.
fn columns(model: &LayerModel, validity: Option<&(String, String)>) -> Map<String, Value> {
    let mut declared: Map<String, Value> = model
        .semantics
        .columns
        .iter()
        .filter_map(|(name, column_type)| Some((name.clone(), json!(column_type.as_ref()?))))
        .collect();
    let declares_columns: bool = !declared.is_empty();
    let validity_columns = validity.into_iter().flat_map(|(start, end)| [start, end]);
    for column in validity_columns.filter(|_| declares_columns) {
        declared
            .entry(column.clone())
            .or_insert_with(|| json!(VALIDITY_COLUMN_TYPE));
    }
    declared
}

/// The document of a model whose header declares semantics, its relation being `relation`.
pub(crate) fn model_document(model: &LayerModel, relation: &str) -> Value {
    let semantics: &SemanticModel = &model.semantics.model;
    let validity: Option<&(String, String)> = semantics
        .entities
        .iter()
        .find_map(|entity| entity.validity.as_ref());
    let entities: Map<String, Value> = semantics
        .entities
        .iter()
        .map(|declared| (declared.name.clone(), entity(declared)))
        .collect();
    let metrics: Map<String, Value> = semantics
        .metrics
        .iter()
        .map(|declared| (declared.name.clone(), metric(declared)))
        .collect();
    let time: Option<Value> = semantics
        .default_time_dimension
        .as_ref()
        .map(|time| json!(time.column));
    let entry: Map<String, Value> = object(vec![
        ("relation", Some(json!(relation))),
        ("description", text(model.semantics.description.as_ref())),
        ("default_time_dimension", time),
        (
            "validity",
            validity.map(|(start, end)| json!({ "start": start, "end": end })),
        ),
        ("columns", non_empty(columns(model, validity))),
        ("entities", Some(Value::Object(entities))),
        (
            "dimensions",
            Some(Value::Object(dimensions(semantics, validity))),
        ),
        ("metrics", non_empty(metrics)),
    ]);
    json!({ "path": model.path, "semantic_model": { model.name.clone(): entry } })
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
