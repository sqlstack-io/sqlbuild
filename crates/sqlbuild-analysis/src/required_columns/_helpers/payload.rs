//! Expression payloads as serialized key-value trees, and walks over them.

use dagnet_core::text::main::python_casefold::python_casefold;
use serde_json::{Map, Value};
use sqlbabel_syntax::Expression;

use crate::required_columns::_helpers::tree::payload;
use crate::required_columns::constants::{
    KIND_COLUMN, KIND_LAMBDA, KIND_SELECT, KIND_SUBQUERY, SET_OPERATION_KINDS,
};

/// The payload field `key`, unless it holds an expression or a list of expressions.
pub(crate) fn arg(expression: &Expression, key: &str) -> Option<Value> {
    plain_value(payload(expression).remove(key))
}

/// `value`, unless it is an expression or a list of expressions.
pub(crate) fn plain_value(value: Option<Value>) -> Option<Value> {
    let value: Value = value?;
    serde_json::from_value::<Expression>(value.clone()).err()?;
    serde_json::from_value::<Vec<Expression>>(value.clone()).err()?;
    Some(value)
}

/// `_payload_name`: a payload mapping's string `name`, else empty.
pub(crate) fn payload_name(payload: Option<&Value>) -> String {
    payload
        .and_then(Value::as_object)
        .and_then(|map| map.get("name"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// A column reference: its name, its qualifier or empty, and whether the name is quoted.
pub(crate) type ColumnRef = (String, String, bool);

/// `_column_refs_in_payload`: each column outside nested queries, in sorted key order.
pub(crate) fn column_refs_in_payload(payload: Option<&Value>) -> Vec<ColumnRef> {
    match payload {
        Some(Value::Array(items)) => items
            .iter()
            .flat_map(|item| column_refs_in_payload(Some(item)))
            .collect(),
        Some(Value::Object(map)) => object_column_refs(map),
        _ => Vec::new(),
    }
}

fn object_column_refs(map: &Map<String, Value>) -> Vec<ColumnRef> {
    let nested_query: bool = map.contains_key(KIND_SUBQUERY)
        || map.contains_key(KIND_SELECT)
        || SET_OPERATION_KINDS
            .iter()
            .any(|kind| map.contains_key(*kind));
    if nested_query {
        return Vec::new();
    }
    if let Some(Value::Object(lambda)) = map.get(KIND_LAMBDA) {
        let parameters: Vec<String> = match lambda.get("parameters") {
            Some(Value::Array(parameters)) => parameters
                .iter()
                .map(|parameter| python_casefold(&payload_name(Some(parameter))))
                .collect(),
            _ => Vec::new(),
        };
        return without_lambda_parameters(column_refs_in_payload(lambda.get("body")), &parameters);
    }
    if let Some(Value::Object(column)) = map.get(KIND_COLUMN) {
        return vec![(
            payload_name(column.get("name")),
            payload_name(column.get("table")),
            payload_quoted(column.get("name")),
        )];
    }
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    keys.into_iter()
        .flat_map(|key| column_refs_in_payload(map.get(key)))
        .collect()
}

/// Whether a payload identifier is quoted.
pub(crate) fn payload_quoted(payload: Option<&Value>) -> bool {
    payload
        .and_then(|value| value.get("quoted"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Column references that are not a lambda's own unqualified parameters.
pub(crate) fn without_lambda_parameters(
    refs: Vec<ColumnRef>,
    parameters: &[String],
) -> Vec<ColumnRef> {
    refs.into_iter()
        .filter(|(name, table, _)| {
            !table.is_empty() || !parameters.contains(&python_casefold(name))
        })
        .collect()
}
