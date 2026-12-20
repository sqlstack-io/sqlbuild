//! Names and help the semantic layer's checks use.

/// The time dimension every metric is read along.
pub const METRIC_TIME: &str = "metric_time";
/// What separates an entity from the dimension or entity after it.
pub const PATH_SEPARATOR: &str = "__";
/// The grains a time dimension may be read at.
pub const GRAINS: [&str; 7] = [
    "second", "minute", "hour", "day", "week", "month", "quarter",
];
/// The coarsest grain, kept apart so `GRAINS` reads finest first.
pub const YEAR_GRAIN: &str = "year";
/// Words an expression may use that name no metric.
pub const SQL_WORDS: [&str; 41] = [
    "and",
    "or",
    "not",
    "null",
    "is",
    "in",
    "case",
    "when",
    "then",
    "else",
    "end",
    "true",
    "false",
    "as",
    "between",
    "like",
    "ilike",
    "similar",
    "escape",
    "distinct",
    "from",
    "interval",
    "current_date",
    "current_time",
    "current_timestamp",
    "over",
    "partition",
    "by",
    "order",
    "filter",
    "where",
    "exists",
    "at",
    "time",
    "zone",
    "asc",
    "desc",
    "nulls",
    "first",
    "last",
    "to",
];
/// The operator after which an expression names a type, not a metric.
pub const CAST_OPERATOR: &str = "::";
/// The function whose first argument is a date field, not a metric.
pub const EXTRACT_WORD: &str = "extract";
/// The word after which an expression names a type, not a metric.
pub const CAST_WORD: &str = "as";
/// The fewest parts a dimension path has when a grain ends it: an entity, a dimension and the grain.
pub const GRAINED_PATH_PARTS: usize = 3;
/// The header key errors in a model's semantics are found after.
pub const SEMANTIC_KEY: &str = "semantic";
/// Help for a metric name two models declare.
pub const QUALIFY_HELP: &str = "write it as <model>.<metric>";
/// Help for an unknown dimension reference.
pub const DIMENSION_HELP: &str = "name a dimension as <entity>__<dimension>, through entities \
     joined in order, or as metric_time or metric_time__<grain>";
/// The `[semantic]` key naming the time spine, and the keys of its model and period column.
pub const TIME_SPINE_KEY: &str = "time_spine";
pub const TIME_SPINE_MODEL_KEY: &str = "model";
pub const TIME_SPINE_COLUMN_KEY: &str = "column";
pub const TIME_SPINE_GRANULARITY_KEY: &str = "granularity";
/// The version of `target/semantic.json`'s format, which readers check first.
pub const SEMANTIC_JSON_VERSION: u64 = 1;
/// The granularity a time dimension is read at when its model names none.
pub const DEFAULT_GRANULARITY: &str = "day";
/// The header key that binds a model to a SCHEMA declaration, whose columns discovery does not read.
pub const MODEL_SCHEMA_KEY: &str = "model_schema";
/// The type of the validity columns a snapshot writes beside its declared columns.
pub const VALIDITY_COLUMN_TYPE: &str = "TIMESTAMP";
