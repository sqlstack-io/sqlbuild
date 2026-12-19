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
/// Why SQLLoad 0.107.0 refuses a coalesced cursor on a Python table, which the stand-in source is.
pub(crate) const PYTHON_CURSOR_REASON: &str = "a Python table's cursor is one field of the rows it \
     yields; yield the first set value as one field (such as row[\"updated_at\"] or \
     row[\"created_at\"]) and name that field";
/// The same refusal in a sink's terms.
pub(crate) const SINK_CURSOR_REASON: &str =
    "a sink's cursor is one column of the model's table; name one column";
