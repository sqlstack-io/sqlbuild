//! The names a model sink's SQLLoad check project uses.

/// The project table of SQLLoad's connections.
pub(crate) const CONNECTIONS: &str = "connections";
/// The project table of SQLLoad's targets, which holds the sink as one.
pub(crate) const TARGETS: &str = "targets";
/// The target SQLLoad loads into when a source names none.
pub(crate) const DEFAULT_TARGET: &str = "default_target";
/// A source's per-table settings.
pub(crate) const TABLES: &str = "tables";
/// A source's destination table name.
pub(crate) const TABLE_NAME: &str = "table_name";
/// The module SQLLoad names the stand-in source's tables by in its messages.
pub(crate) const STAND_IN_MODULE: &str = "sinks";
