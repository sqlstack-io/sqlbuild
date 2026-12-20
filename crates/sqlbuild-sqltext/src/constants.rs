pub(crate) const COLUMNS_KEY: &str = "columns";
pub(crate) const CONSTANT_CALL: &str = "constant";
pub(crate) const INLINE_SQL_HOOK: &str = "inline_sql";
/// The deepest authored header value nesting; YAML and JSON readers bound theirs the same way.
pub(crate) const MAX_HEADER_NESTING_DEPTH: usize = 256;
pub(crate) const OUTSIDE_KEY: &str = "outside";
pub(crate) const SQL_HOOK: &str = "sql";
/// The MODEL header key listing the sinks that deliver the model's table.
pub(crate) const SINKS_KEY: &str = "sinks";
/// A sink entry's key narrowing the targets it delivers on.
pub(crate) const SINK_TARGETS_KEY: &str = "targets";
pub(crate) const THRESHOLDS_KEY: &str = "thresholds";
pub(crate) const TYPE_KEY: &str = "type";
/// The prefix that opens a SQL placeholder.
pub(crate) const PLACEHOLDER_PREFIX: &str = "@@@";
