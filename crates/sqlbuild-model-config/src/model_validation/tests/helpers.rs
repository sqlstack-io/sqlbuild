use crate::errors::ConfigError;
use crate::model_validation::main::validate_model_config::validate_model_config;
use std::collections::BTreeMap;

use crate::model_sinks::models::SinkTarget;
use crate::model_validation::models::{
    ModelReference, ModelValidationFacts, ProjectValidationFacts, ValidationStop,
};
use crate::model_validation::tests::test_types::ConfiguredSinkTarget;
use crate::tests::test_types::Value;

/// The validator error `model 'orders_daily': <text>`.
pub(super) fn validator_error(text: &str) -> ValidationStop {
    ValidationStop::Error(ConfigError::compile(format!(
        "model 'orders_daily': {text}"
    )))
}

/// Validate `config` for `orders_daily`; a `kind!:name` reference is one its resolver rejects.
pub(super) fn validation_outcome(
    config: Vec<(&'static str, Value)>,
    references: &[&str],
    query_sql: &str,
) -> String {
    let references: Vec<ModelReference> = references
        .iter()
        .filter_map(|reference| reference.split_once(':'))
        .map(|(kind, name)| ModelReference {
            kind: kind.trim_end_matches('!').to_owned(),
            name: name.to_owned(),
            externally_rejected: kind.ends_with('!'),
        })
        .collect();
    let facts = ModelValidationFacts {
        model_name: "orders_daily",
        relative_path: "sql/models/marts/orders_daily.sql",
        references: &references,
        declared_columns: None,
        query_sql,
        retention_unmanaged: true,
        table_type_declared: false,
        unnamed_warehouse_targets: true,
    };
    let entries: Vec<(Value, Value)> = config
        .into_iter()
        .map(|(key, value)| (Value::Str(key), value))
        .collect();
    validate_model_config(entries, &project(), &facts)
        .map_or_else(stop_text, |()| "accepted".to_owned())
}

fn stop_text(stop: ValidationStop) -> String {
    stop.into_error()
        .map_or_else(|index| format!("external {index}"), |error| error.message)
}

/// A list of strings.
pub(super) fn strings(values: &[&str]) -> Value {
    Value::List(values.iter().map(|value| Value::Str(leak(value))).collect())
}

/// A string that lives for the whole test run.
fn leak(value: &str) -> &'static str {
    Box::leak(value.to_owned().into_boxed_str())
}

/// A mapping from string keys.
pub(super) fn map(entries: Vec<(&'static str, Value)>) -> Value {
    Value::Map(
        entries
            .into_iter()
            .map(|(key, value)| (Value::Str(key), value))
            .collect(),
    )
}

/// The project's resources and custom materializations.
pub(super) fn project() -> ProjectValidationFacts {
    let names = |values: &[&str]| values.iter().map(|value| (*value).to_owned()).collect();
    ProjectValidationFacts {
        custom_materializations: names(&["ledger"]),
        microbatch_concurrency: false,
        models: names(&["orders", "customers"]),
        seeds: names(&["regions"]),
        sources: names(&["raw.orders"]),
        functions: names(&["cents", "order_lines"]),
        table_functions: names(&["order_lines"]),
        adapter: Some("snowflake".to_owned()),
        same_column_name: |_, left, right| left.eq_ignore_ascii_case(right),
        alias_problem: |_, _| None,
        warehouse_names: [(
            "prod".to_owned(),
            ["large", "small"].into_iter().map(str::to_owned).collect(),
        )]
        .into(),
        sink_targets: BTreeMap::new(),
    }
}

/// Validate `config` for `orders_daily` in a project whose targets configure `targets`' sinks: `(target, file, [(sink, enabled, file)])`.
pub(super) fn sink_outcome(
    config: Vec<(&'static str, Value)>,
    targets: &[ConfiguredSinkTarget],
) -> String {
    let facts = ModelValidationFacts {
        model_name: "orders_daily",
        relative_path: "sql/models/marts/orders_daily.sql",
        references: &[],
        declared_columns: None,
        query_sql: "select 1",
        retention_unmanaged: true,
        table_type_declared: false,
        unnamed_warehouse_targets: false,
    };
    let mut project: ProjectValidationFacts = project();
    project.sink_targets = targets
        .iter()
        .map(|(target, file, sinks)| {
            let sinks = sinks
                .iter()
                .map(|(sink, enabled, file)| ((*sink).to_owned(), (*enabled, (*file).to_owned())))
                .collect();
            (
                (*target).to_owned(),
                SinkTarget {
                    file: (*file).to_owned(),
                    sinks,
                },
            )
        })
        .collect();
    let entries: Vec<(Value, Value)> = config
        .into_iter()
        .map(|(key, value)| (Value::Str(key), value))
        .collect();
    validate_model_config(entries, &project, &facts)
        .map_or_else(stop_text, |()| "accepted".to_owned())
}

/// An append incremental config with a daily timestamp cursor, plus `extra`.
pub(super) fn incremental(extra: Vec<(&'static str, Value)>) -> Vec<(&'static str, Value)> {
    let mut config = vec![
        ("materialized", Value::Str("incremental")),
        ("incremental_strategy", Value::Str("append")),
        ("cursor", Value::Str("updated_at")),
        ("cursor_type", Value::Str("timestamp")),
        ("cursor_grain", Value::Str("day")),
    ];
    config.extend(extra);
    config
}

/// A timestamp snapshot config, plus `extra`.
pub(super) fn snapshot(extra: Vec<(&'static str, Value)>) -> Vec<(&'static str, Value)> {
    let mut config = vec![
        ("materialized", Value::Str("snapshot")),
        ("unique_key", Value::Str("order_id")),
        ("snapshot_strategy", Value::Str("timestamp")),
        ("updated_at", Value::Str("updated_at")),
    ];
    config.extend(extra);
    config
}

/// The first column-rename error message for `orders` with these columns, if any.
pub(super) fn column_migration_message(
    materialized: Option<&str>,
    model_migrates: bool,
    columns: &[(&str, Option<&str>)],
) -> Option<String> {
    let columns: Vec<crate::model_validation::models::ColumnMigration> = columns
        .iter()
        .map(
            |(name, origin)| crate::model_validation::models::ColumnMigration {
                name: (*name).to_owned(),
                migrate_from: origin.map(str::to_owned),
            },
        )
        .collect();
    crate::model_validation::main::validate_column_migrations::validate_column_migrations(
        "orders",
        materialized,
        model_migrates,
        &columns,
    )
    .err()
    .map(|error| error.message)
}

/// A table config with `extra` keys.
pub(super) fn table(extra: Vec<(&'static str, Value)>) -> Vec<(&'static str, Value)> {
    let mut config: Vec<(&'static str, Value)> = vec![("materialized", Value::Str("table"))];
    config.extend(extra);
    config
}

/// One named layout block of fields, as a MODEL header entry.
pub(super) fn block(
    name: &'static str,
    fields: Vec<(&'static str, Value)>,
) -> (&'static str, Value) {
    (name, map(fields))
}

/// A `sinks` value of entries, each a mapping.
pub(super) fn sinks(entries: Vec<Vec<(&'static str, Value)>>) -> Value {
    Value::List(entries.into_iter().map(map).collect())
}

/// A sink entry's `to <sink>`.
pub(super) fn to(sink: &'static str) -> (&'static str, Value) {
    ("to", Value::Str(sink))
}

/// A table model with `sinks_value` as its `sinks`.
pub(super) fn table_with(sinks_value: Value) -> Vec<(&'static str, Value)> {
    vec![
        ("materialized", Value::Str("table")),
        ("sinks", sinks_value),
    ]
}
