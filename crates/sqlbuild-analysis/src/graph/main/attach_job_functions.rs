use std::collections::BTreeMap;

use crate::graph::_helpers::jobs::named_functions;
use crate::graph::models::ProjectGraph;

/// Record, for jobs attached as resolved keys, the functions each one's `(select, exclude)` as written names, so only those take its settings.
pub fn attach_job_functions(
    mut graph: ProjectGraph,
    written: &BTreeMap<String, (Vec<String>, Vec<String>)>,
) -> ProjectGraph {
    let functions = written
        .iter()
        .map(|(job, (select, exclude))| (job.clone(), named_functions(&graph, select, exclude)))
        .collect();
    graph.job_functions = Some(functions);
    graph
}
