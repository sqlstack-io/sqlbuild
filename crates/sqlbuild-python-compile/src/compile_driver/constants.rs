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
