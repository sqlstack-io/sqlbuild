//! Constants of the planner identity bindings.

/// The keywords the `build_stale_out_of_selection_warnings` entry requires and accepts.
pub(crate) const BUILD_STALE_OUT_OF_SELECTION_WARNINGS_OPTIONS: (&[&str], &[&str]) = (
    &[
        "original_scope",
        "execution_scope",
        "changes",
        "snapshot",
        "version_identities",
        "source_freshness",
    ],
    &["include_sources", "model_changes_complete"],
);
