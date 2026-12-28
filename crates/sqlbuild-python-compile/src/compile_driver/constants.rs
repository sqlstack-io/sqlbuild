//! Constants of the compile driver bindings.

/// The keywords the `build_deferred_locations` entry requires and accepts.
pub(crate) const BUILD_DEFERRED_LOCATIONS_OPTIONS: (&[&str], &[&str]) = (
    &[
        "project",
        "deferred_target_config",
        "effective_vars",
        "default_schema",
        "default_database",
        "render_qualified_name",
    ],
    &[],
);

/// The keywords the `discover_project_inputs` entry requires and accepts.
pub(crate) const DISCOVER_PROJECT_INPUTS_OPTIONS: (&[&str], &[&str]) = (
    &["project_dir"],
    &[
        "sql_analysis_enabled_override",
        "extract_output_column_locations",
        "secret_policy",
    ],
);

/// The resource type of a sink's plan key.
pub(crate) const SINK_RESOURCE: &str = "sink";
/// The plan reason of a model rebuilt from scratch on purpose, as `--full-refresh` or a job asks.
pub(crate) const FULL_REFRESH_REASON: &str = "full_refresh";
/// The plan action of a model the build does not run.
pub(crate) const SKIP_ACTION: &str = "skip";
/// The action of a sink its model's full refresh reloads.
pub(crate) const RELOAD_ACTION: &str = "reload";
/// The action of a sink whose selected model the plan skips, so it has no fresh table to deliver.
pub(crate) const SKIPPED_ACTION: &str = "skipped";

/// The phase that validates model contracts, as progress names it.
pub(crate) const CONTRACTS_PHASE: &str = "Model contracts";

/// The phase of a Python node that runs after the SQL it reads.
pub(crate) const READ_SIDE_PHASE: &str = "read_side";
