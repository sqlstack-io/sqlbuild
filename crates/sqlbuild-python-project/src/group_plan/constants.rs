//! The work a group plan shares, as the plan's work counts name it.

/// Job selections resolved to attach jobs to a graph.
pub(crate) const JOB_SELECTION_RESOLUTIONS: &str = "job_selection_resolutions";
/// Times a project's attached-audit gate and hook-read edges were built.
pub(crate) const EXECUTION_GATE_EDGE_BUILDS: &str = "execution_gate_edge_builds";
/// Times a planner scope's edges were built as the dicts its public fields return.
pub(crate) const SCOPE_EDGE_PROJECTIONS: &str = "scope_edge_projections";
/// Times the closed shapes of a project's relations were built for binding diagnostics.
pub(crate) const PROJECT_SHAPE_BUILDS: &str = "project_shape_builds";
/// Times a project's execution dependencies were built for planner scopes.
pub(crate) const SCOPE_GRAPH_BUILDS: &str = "scope_graph_builds";
/// Times a project's execution order and downstream edges were built for planner scopes.
pub(crate) const SCOPE_ORDER_BUILDS: &str = "scope_order_builds";
/// Times a native node pair was converted to a `CompiledObjectKey`, which a group plan's members share.
pub(crate) const OBJECT_KEY_BUILDS: &str = "object_key_builds";
