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
pub const MODEL_SESSION: &str = "sqlbuild_model_warehouse";
/// The connection kind of a DuckDB file, which SQLBuild's own DuckDB opens for a sink that writes into it.
pub(crate) const DUCKDB_KIND: &str = "duckdb";
/// The connection kind of a MotherDuck database, which SQLBuild's own DuckDB opens for a sink that writes into it.
pub(crate) const MOTHERDUCK_KIND: &str = "motherduck";
/// A connection's and a target's database.
pub(crate) const DATABASE: &str = "database";
/// What a DuckDB database setting starts with when the database lives only in memory.
pub(crate) const DUCKDB_MEMORY_DATABASE: &str = ":memory:";
/// How rows get into MotherDuck, and the `type` of the route a caller's session can't take.
pub(crate) const LOAD_METHOD: &str = "load_method";
pub(crate) const LOAD_METHOD_TYPE: &str = "type";
pub(crate) const EXTERNAL_STAGE: &str = "external_stage";
/// The one MotherDuck database prefix SQLBuild's MotherDuck adapter opens.
pub(crate) const MOTHERDUCK_PREFIX: &str = "md:";
/// The keys of a sink's DuckDB or MotherDuck connection that SQLBuild's adapter opens it with; SQLLoad's others it reads itself.
pub const DESTINATION_KEYS: &[&str] = &["database", "token"];
