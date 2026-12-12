//! Type trees from SQLBabel's parsers: Postgres's type grammar, or a cast target's type.

use serde_json::Value;
use sqlbabel_parse::parse_strict;
use sqlbabel_syntax::Expression;
use sqlbabel_syntax::expressions::types::models::DataType;
use sqlbabel_syntax::tokens::models::Dialect;

use crate::parse_guard::main::sqlbabel_parse_options::sqlbabel_parse_options;
use crate::warehouse_types::constants::{
    CAST_KEY, CAST_TARGET_KEY, DATA_TYPE_KEY, NAMED_TYPE_TAG, USER_DEFINED_TYPE_TAG,
};
use crate::warehouse_types::main::user_defined_custom::user_defined_custom;

/// `spelling` read by `sqlbabel-syntax-postgres`'s type grammar.
pub(crate) fn postgres_type(spelling: &str) -> Result<Value, String> {
    let data_type =
        sqlbabel_syntax_postgres::parse_type(spelling).map_err(|error| format!("{error:?}"))?;
    serde_json::to_value(data_type).map_err(|error| error.to_string())
}

/// `spelling` read as a cast target by SQLBabel's core parser for `dialect`.
pub(crate) fn core_type(spelling: &str, dialect: Dialect) -> Result<Value, String> {
    let statements: Vec<Expression> =
        parse_strict(&cast(spelling), dialect, &sqlbabel_parse_options())
            .map_err(|error| format!("{error:?}"))?;
    single_cast_target(spelling, &statements)
}

/// `spelling` read as a cast target by `sqlbabel-syntax-bigquery`.
pub(crate) fn bigquery_type(spelling: &str) -> Result<Value, String> {
    let statements: Vec<Expression> = sqlbabel_syntax_bigquery::parse_strict(&cast(spelling))
        .map_err(|error| format!("{error:?}"))?
        .statements;
    single_cast_target(spelling, &statements)
}

/// A statement that casts NULL to `spelling`.
fn cast(spelling: &str) -> String {
    format!("SELECT CAST(NULL AS {spelling})")
}

/// The target type of the one cast in the one statement, or why `spelling` is not one type.
fn single_cast_target(spelling: &str, statements: &[Expression]) -> Result<Value, String> {
    let tree: Value = serde_json::to_value(statements).map_err(|error| error.to_string())?;
    match (statements.len(), cast_targets(&tree).as_slice()) {
        (1, [target]) => unnamed((*target).clone()),
        _ => Err(format!("`{spelling}` is not a single type name")),
    }
}

/// `tree` with written types such as `NUMBER(10, 2)` resolved and user-defined names as custom, unquoted.
fn unnamed(tree: Value) -> Result<Value, String> {
    match tree {
        Value::Object(fields)
            if matches!(
                fields.get(DATA_TYPE_KEY).and_then(Value::as_str),
                Some(NAMED_TYPE_TAG | USER_DEFINED_TYPE_TAG)
            ) =>
        {
            let written: Value = Value::Object(fields);
            let data_type: DataType =
                serde_json::from_value(written.clone()).map_err(|error| error.to_string())?;
            match user_defined_custom(&data_type).or_else(|| data_type.unnamed()) {
                Some(denoted) => serde_json::to_value(denoted).map_err(|error| error.to_string()),
                None => Ok(written),
            }
        }
        Value::Object(fields) => Ok(Value::Object(
            fields
                .into_iter()
                .map(|(key, value)| Ok((key, unnamed(value)?)))
                .collect::<Result<_, String>>()?,
        )),
        Value::Array(items) => Ok(Value::Array(
            items
                .into_iter()
                .map(unnamed)
                .collect::<Result<_, String>>()?,
        )),
        other => Ok(other),
    }
}

/// Every cast's target type in `tree`, in order.
fn cast_targets(tree: &Value) -> Vec<&Value> {
    let mut targets: Vec<&Value> = Vec::new();
    let mut pending: Vec<&Value> = vec![tree];
    while let Some(node) = pending.pop() {
        match node {
            Value::Object(fields) => {
                for (key, value) in fields.iter().rev() {
                    pending.push(value);
                    if key == CAST_KEY
                        && let Some(target) = value.get(CAST_TARGET_KEY)
                    {
                        targets.push(target);
                    }
                }
            }
            Value::Array(items) => pending.extend(items.iter().rev()),
            _ => {}
        }
    }
    targets
}
