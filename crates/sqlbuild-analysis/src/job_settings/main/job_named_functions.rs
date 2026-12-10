use std::collections::BTreeSet;

use crate::assembly::project::types::ObjectKey;
use crate::graph::models::ProjectGraph;

/// The functions a job's `select` names itself, less those `exclude` reaches; a function its models only call is not among them.
pub fn job_named_functions(
    graph: &ProjectGraph,
    select: &[String],
    exclude: &[String],
) -> BTreeSet<ObjectKey> {
    crate::graph::_helpers::jobs::named_functions(graph, select, exclude)
}
