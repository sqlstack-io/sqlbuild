//! Public constants of plan output.

/// The plan JSON key of what `--changed` would run, hold back and skip.
pub const CHANGED_KEY: &str = "changed";
/// The plan JSON listing the named jobs whose own audit failures hold nothing back.
pub const IGNORE_AUDIT_FAILURES_JOBS_KEY: &str = "ignore_audit_failures_jobs";
/// The plan JSON listing the named jobs whose own models rebuild from scratch.
pub const FULL_REFRESH_JOBS_KEY: &str = "full_refresh_jobs";
/// The plan JSON mapping each named job to the warehouse its nodes run on.
pub const WAREHOUSE_JOBS_KEY: &str = "job_warehouses";
/// The plan JSON mapping each named job to the most of its nodes the build runs at once.
pub const CONCURRENCY_JOBS_KEY: &str = "job_concurrency";
/// The plan JSON mapping what decided whether SQL unit tests run (`--no-tests`, `job <name>`, `target <name>`) to its value.
pub const RUN_TESTS_JSON_KEY: &str = "run_tests";
/// The plan JSON mapping what decided whether the build creates functions (`--no-functions`, `job <name>`, `target <name>`) to its value.
pub const BUILD_FUNCTIONS_JSON_KEY: &str = "build_functions";
/// The plan JSON reason of a model built under a new name.
pub const RENAMED_REASON: &str = "renamed";
/// The `CursorOverrides` fields that set a cursor window.
pub const CURSOR_WINDOW_FIELDS: [&str; 6] =
    ["start_ts", "end_ts", "start_int", "end_int", "start", "end"];
/// The plan field holding the loads of its loaders.
pub const LOADER_ENTRIES: &str = "source_load_entries";
/// The plan field holding the `load:` nodes it runs, each saying whether it sets a cursor column.
pub const LOAD_ENTRIES: &str = "load_entries";
/// The plan field holding the model sinks it selects, each saying whether a cursor window bounds it.
pub const SINK_ENTRIES: &str = "sink_entries";
/// The plan entries whose cursor column takes a run's cursor window.
pub const CURSOR_ENTRY_FIELDS: [&str; 2] = ["model_entries", LOADER_ENTRIES];
/// The Python node kind a build plans that takes its cursor window, which it reads at run time.
pub const PYTHON_WINDOW_KIND: &str = "asset";
/// The command that only loads, so a cursor window must bound every loader it runs.
pub const LOAD_COMMAND: &str = "load";
/// What to do when no selected node takes a run's cursor window.
pub const UNUSED_WINDOW_HELP: &str = "select an incremental model, a loader or load with \
    cursor_column, a cursor delete_insert sink, or a Python asset, or leave out the cursor window";
/// What to do when `sqb load` refuses a cursor window over a loader without a cursor column.
pub const UNBOUNDED_LOAD_HELP: &str =
    "set cursor_column on the @loader, or leave its source out with --exclude";
