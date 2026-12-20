//! The keys and values a MODEL header's `semantic (...)` block accepts.

/// The keys of the block itself.
pub const SEMANTIC_KEYS: [&str; 4] = [
    "default_time_dimension",
    "dimensions",
    "metrics",
    "entities",
];
pub const DEFAULT_TIME_DIMENSION_KEY: &str = "default_time_dimension";
pub const DIMENSIONS_KEY: &str = "dimensions";
pub const METRICS_KEY: &str = "metrics";
pub const ENTITIES_KEY: &str = "entities";
/// The keys one dimension, metric and entity may set.
pub const DIMENSION_KEYS: [&str; 2] = ["expr", "description"];
pub const METRIC_KEYS: [&str; 6] = [
    "agg",
    "expr",
    "metric",
    "time_shift",
    "filter",
    "description",
];
pub const ENTITY_KEYS: [&str; 2] = ["column", "columns"];
pub const GRANULARITY_KEY: &str = "granularity";
/// The aggregations a metric's `agg` may name.
pub const AGGREGATIONS: [&str; 6] = ["sum", "count", "count_distinct", "avg", "min", "max"];
/// The materialization whose unique key becomes a point-in-time entity.
pub const SNAPSHOT_MATERIALIZATION: &str = "snapshot";
/// The validity columns a snapshot writes when it does not name its own.
pub const VALID_FROM_DEFAULT: &str = "valid_from";
pub const VALID_TO_DEFAULT: &str = "valid_to";
/// The label errors name the block by.
pub const SEMANTIC_LABEL: &str = "model semantic";
/// The header entries a model's semantics are read from.
pub const SEMANTIC_HEADER_KEY: &str = "semantic";
pub const COLUMNS_HEADER_KEY: &str = "columns";
pub const AUDITS_HEADER_KEY: &str = "audits";
pub const KEYS_HEADER_KEY: &str = "keys";
pub const DESCRIPTION_HEADER_KEY: &str = "description";
/// The snapshot settings a point-in-time entity is read from, in `SnapshotNodes` order.
pub const SNAPSHOT_HEADER_KEYS: [&str; 4] = [
    "materialized",
    "unique_key",
    "valid_from_column",
    "valid_to_column",
];
