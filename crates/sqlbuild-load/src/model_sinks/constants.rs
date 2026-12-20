//! The names a model sink's SQLLoad check project uses.

/// The project table of SQLLoad's connections.
pub(crate) const CONNECTIONS: &str = "connections";
/// The project table of SQLLoad's targets, which holds the sink as one.
pub(crate) const TARGETS: &str = "targets";
/// The target SQLLoad loads into when a source names none.
pub(crate) const DEFAULT_TARGET: &str = "default_target";
/// The project table of SQLLoad's sources, which holds the model as one.
pub(crate) const SOURCES: &str = "sources";
/// A source's per-table settings.
pub(crate) const TABLES: &str = "tables";
/// A table's destination table name.
pub(crate) const TABLE_NAME: &str = "name";
/// A table's query, whose rows are the table.
pub(crate) const SQL: &str = "sql";
/// A source's kind.
pub(crate) const KIND: &str = "kind";
/// The kind of a source that reads through its caller's session.
pub(crate) const SESSION_KIND: &str = "session";
/// A source's connection.
pub(crate) const CONNECTION: &str = "connection";
/// The name the model's warehouse session is attached by, which the model's source reads through.
pub(crate) const MODEL_SESSION: &str = "sqlbuild_model_warehouse";
