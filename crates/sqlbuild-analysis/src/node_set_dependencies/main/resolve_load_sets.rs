//! `resolve_load_sets`: a load's `job:` and `tag:` dependencies as the end nodes each set reduces to.

use std::collections::{BTreeMap, BTreeSet};

use crate::graph::errors::SelectorError;
use crate::graph::models::{JobSelection, ProjectGraph};
use crate::node_set_dependencies::_helpers::combined::Combined;
use crate::node_set_dependencies::_helpers::sets::{end_nodes, members};
use crate::node_set_dependencies::models::{DependantNode, GraphNode, NodeSetDependency};
use crate::python_selection::main::attach_python_jobs::attach_python_jobs;
use crate::python_selection::models::{PythonSelectionGraph, SqlSelectionGraph};

/// The kind a load has in a set dependency's messages.
const LOAD_KIND: &str = "load";

/// Each of `load`'s `sets` reduced to the end nodes of its members, in order, or the first set naming none.
pub fn resolve_load_sets(
    (sql, python): (SqlSelectionGraph<'_>, &PythonSelectionGraph),
    (load, sets): (&str, &[NodeSetDependency]),
    catalog: &BTreeMap<String, JobSelection>,
) -> Result<Vec<Vec<GraphNode>>, SelectorError> {
    let jobs: ProjectGraph = attach_python_jobs(sql, python, catalog.clone());
    let with_jobs: SqlSelectionGraph<'_> = SqlSelectionGraph {
        graph: &jobs,
        ..sql
    };
    let combined: Combined = Combined::new(sql, python);
    let dependant: DependantNode = DependantNode {
        name: load.to_owned(),
        kind: LOAD_KIND.to_owned(),
        sets: sets.to_vec(),
    };
    sets.iter()
        .map(|dependency| {
            let found: BTreeSet<GraphNode> =
                members((with_jobs, python), (&dependant, dependency), catalog)?;
            Ok(end_nodes(&combined, &found))
        })
        .collect()
}
