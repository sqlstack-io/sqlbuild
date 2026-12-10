//! The names a loader's SQLLoad project uses where the project leaves them unset.

/// The target a loader loads into when the project names no target.
pub(crate) const LOADER_TARGET: &str = "default";
/// The target's `loader_schema` when the target has no default schema; each run names its own `destination_schema`.
pub(crate) const LOADER_SCHEMA: &str = "main";
/// Where a project keeps the SQLBabel overrides its local tests use.
pub(crate) const LOCAL_OVERRIDES_DIR: &str = "tests/overrides";
/// Where scenario snapshots were written; nothing reads them, so compile refuses a leftover folder.
pub(crate) const SCENARIO_SNAPSHOTS_DIR: &str = "tests/_scenario_snapshots";
/// The `@loader` option that makes SQLLoad write a loader's rows; without it a loader that fills a source writes its own table.
pub(crate) const WRITE_STRATEGY_KEY: &str = "write_strategy";
/// The `@loader` options that shape SQLLoad's cursor window, which only a loader SQLLoad runs gets.
pub(crate) const ENGINE_WINDOW_KEYS: [&str; 3] = ["cursor_start", "lookback", "timezone"];
/// The discovered-input field holding each kind of Python node that may declare `targets`, and the decorator naming it.
pub(crate) const TARGETED_NODE_FIELDS: [(&str, &str); 5] = [
    ("loader_functions", "loader"),
    ("asset_functions", "asset"),
    ("for_each_assets", "asset"),
    ("check_functions", "check"),
    ("discover_functions", "discover"),
];
