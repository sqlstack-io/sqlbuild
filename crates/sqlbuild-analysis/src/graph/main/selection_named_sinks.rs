use std::collections::BTreeSet;

use crate::assembly::project::types::ObjectKey;
use crate::graph::models::ProjectGraph;

/// The model sinks `select` names itself: with `sink:<model>.<sink>`, a glob of it or `kind:sink`, through a job, job group or `jobpath:` whose own selectors name them, or as a past run `run:`, `failed:` or `skipped:` names selected them; not those it reaches through their models. `graph` needs the jobs and past runs `select` names attached.
pub fn selection_named_sinks(graph: &ProjectGraph, select: &[String]) -> BTreeSet<ObjectKey> {
    crate::graph::_helpers::named_sinks::selection_named_sinks(graph, select)
}
