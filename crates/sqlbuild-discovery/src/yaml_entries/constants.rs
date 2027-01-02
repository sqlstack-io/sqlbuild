//! The top-level keys of source and schema YAML documents.

/// The keys a schema YAML file under `seeds/` may declare.
pub(crate) const SEED_FILE_KEYS: [&str; 1] = ["seeds"];
/// The keys a sources YAML file may declare.
pub(crate) const SOURCE_FILE_KEYS: [&str; 4] = ["load", "load_defaults", "loads", "sources"];
/// The key of a sources file's one load.
pub(crate) const LOAD_KEY: &str = "load";
/// The key of a sources file's list of loads.
pub(crate) const LOADS_KEY: &str = "loads";
/// The key of the settings every load of a file's `loads:` shares.
pub(crate) const LOAD_DEFAULTS_KEY: &str = "load_defaults";
/// The load settings `load_defaults` can't set, because each load's own must differ.
pub(crate) const LOAD_UNSHARED_KEYS: [&str; 4] = ["name", "table_name", "tables", "include"];
/// The node kinds a load's `depends_on` entry may name, as `kind:name`.
pub(crate) const LOAD_DEPENDENCY_KINDS: [&str; 8] = [
    "model", "source", "seed", "load", "asset", "loader", "job", "tag",
];
/// What joins a load's name to its table's in the name of a source it fills.
pub(crate) const LOAD_NAME_SEPARATOR: &str = "__";
/// The source entry keys a load decides for the sources it fills, and what each message says to do instead.
pub(crate) const LOAD_OWNED_KEYS: [(&str, &str); 8] = [
    ("database", "the load writes into the target's database"),
    (
        "schema",
        "the load writes into its own destination_schema, or the target's loader_schema",
    ),
    ("expression", "the load decides its table"),
    ("managed", "the load fills it"),
    (
        "write_strategy",
        "set it in the load, with SQLLoad's keys, under `load` or `load.tables`",
    ),
    (
        "cursor_column",
        "set it in the load, with SQLLoad's keys, under `load` or `load.tables`",
    ),
    (
        "unique_key",
        "set it in the load, with SQLLoad's keys, under `load` or `load.tables`",
    ),
    (
        "load_batch_size",
        "set it in the load, with SQLLoad's keys, under `load` or `load.tables`",
    ),
];
/// The source entry key naming its physical table, which a load-filled source may set to the table the load names.
pub(crate) const TABLE_KEY: &str = "table";
/// The source entry keys that place a source outside any load, so its `table:` alone doesn't point at one.
pub(crate) const LOCATION_KEYS: [&str; 4] = ["database", "schema", "expression", "managed"];
/// A load's per-table settings, by `schema.table`.
pub(crate) const LOAD_TABLES_KEY: &str = "tables";
/// A load table's own destination name.
pub(crate) const LOAD_TABLE_NAME_KEY: &str = "name";
/// A files load's destination table name, literal or a template.
pub(crate) const LOAD_FILES_TABLE_NAME_KEY: &str = "table_name";
/// The load setting naming what it reads, and the kind whose literal `table_name` is its one table.
pub(crate) const LOAD_KIND_KEY: &str = "kind";
pub(crate) const FILES_LOAD_KIND: &str = "files";
/// How a name template marks a placeholder, which makes it no literal table name.
pub(crate) const TEMPLATE_OPEN: char = '{';
/// The load setting naming the schema its tables land in, which the sources it fills read.
pub(crate) const DESTINATION_SCHEMA_KEY: &str = "destination_schema";
/// The loading settings of a source a `@loader` fills, and what to do instead of each.
pub(crate) const LOADER_OWNED_KEYS: [(&str, &str); 4] = [
    (
        "write_strategy",
        "set write_strategy= on @loader, which takes SQLLoad's table options",
    ),
    (
        "cursor_column",
        "set cursor_column= on @loader, which takes SQLLoad's table options",
    ),
    (
        "unique_key",
        "set unique_key= on @loader, which takes SQLLoad's table options",
    ),
    (
        "load_batch_size",
        "remove it; SQLLoad sizes the batches it commits",
    ),
];
