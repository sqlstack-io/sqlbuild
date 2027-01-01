//! Command connection sources, keys and wording.

pub const CLI_WAREHOUSE_SOURCE: &str = "--warehouse";
pub const CONNECTION_WAREHOUSE_SOURCE: &str = "connection warehouse";
pub const CONNECTION_DEFAULT_WAREHOUSE_SOURCE: &str = "connection default";
pub const CONNECTION_WAREHOUSE_KEY: &str = "warehouse";
/// The target's own build warehouse, recorded beside a `--warehouse` override; never connected with.
pub const CONFIGURED_WAREHOUSE_KEY: &str = "configured_warehouse";
pub const CONNECTION_SOURCE_KEY: &str = "source";
pub const DBT_PROFILE_CONNECTION_SOURCE: &str = "dbt_profile";
pub const DUCKDB_ADAPTER: &str = "duckdb";
pub const DUCKDB_MEMORY_DATABASE: &str = ":memory:";
/// The connection key holding the folder DuckDB and MotherDuck statements resolve relative file paths from: the project's.
pub const RELATIVE_FILE_ROOT_KEY: &str = "relative_file_root";
/// The adapters whose statements read local files relative to where they run.
pub const RELATIVE_FILE_ADAPTERS: [&str; 2] = ["duckdb", "motherduck"];
/// The connection key of the DuckDB settings applied on connect.
pub const DUCKDB_SETTINGS_KEY: &str = "settings";
/// The DuckDB setting naming folders it searches for relative file paths, so a connection setting it keeps its relative paths.
pub const FILE_SEARCH_PATH_SETTING: &str = "file_search_path";
/// The name prefix of the in-memory database a configured `:memory:` resolves to, one per project in a process.
pub const DUCKDB_PROCESS_MEMORY_DATABASE_PREFIX: &str = ":memory:sqlbuild_";
/// Hex digits of the project directory's hash that name its in-memory database.
pub const DUCKDB_PROCESS_MEMORY_HASH_DIGITS: usize = 16;
pub const LOCAL_CONFIG_FILENAME: &str = "sqlbuild_local.toml";
/// Connection keys a dbt profile connection routes on rather than connects with.
pub const DBT_PROFILE_ROUTING_KEYS: [&str; 5] =
    ["source", "profile", "target", "project_dir", "profiles_dir"];
/// Keys that suggest a Snowflake connection was given to the DuckDB adapter.
pub const SNOWFLAKE_LIKE_KEYS: [&str; 5] =
    ["account", "authenticator", "role", "token", "warehouse"];
pub(crate) const WAREHOUSE_ERROR_CODE: &str = "C261";
pub(crate) const UNSUPPORTED_WAREHOUSE_CODE: &str = "C260";
pub(crate) const SETTING_SNIPPET_INDENT: &str = "            ";
/// Two quotes around at least one character.
pub(crate) const MIN_QUOTED_IDENTIFIER_LENGTH: usize = 3;
/// The warehouse group each CLI command uses; a location's metadata syncs use the cheap `sync` group.
pub const COMMAND_WAREHOUSE_GROUPS: [(&str, Option<&str>); 34] = [
    ("audit", Some("build")),
    ("build", Some("build")),
    ("check", Some("build")),
    ("clone", Some("build")),
    ("dbt", Some("build")),
    ("load", Some("build")),
    ("plan", Some("build")),
    ("review", Some("build")),
    ("seed", Some("build")),
    ("contract", Some("query")),
    ("cost", Some("query")),
    ("debug", Some("query")),
    ("diff", Some("query")),
    ("preview", Some("query")),
    ("metrics", Some("query")),
    ("freshness", Some("query")),
    ("query", Some("query")),
    ("recall", Some("query")),
    ("janitor", Some("query")),
    ("scenario", Some("query")),
    ("test", Some("query")),
    ("location", Some("sync")),
    ("clean", None),
    ("compile", None),
    ("dag", None),
    ("format", None),
    ("init", None),
    ("lineage", None),
    ("mv", None),
    ("playground", None),
    ("rename", None),
    ("rules", None),
    ("scope", None),
    ("skills", None),
];
