//! Constants of the planner changes bindings.

/// The keywords the `detect_model_changes` entry requires and accepts.
pub(crate) const DETECT_MODEL_CHANGES_OPTIONS: (&[&str], &[&str]) = (
    &[
        "model",
        "snapshot",
        "sql_analysis_enabled",
        "query_change_tracking",
        "full_refresh",
    ],
    &[
        "function_local_hashes",
        "hook_version_hashes",
        "expected_version_hash",
        "expected_metadata_json",
    ],
);
