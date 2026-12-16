//! Loads' `job:` and `tag:` dependencies, resolved over the resources a compile has assembled so far.

use std::collections::BTreeMap;

use crate::graph::_helpers::python_nodes::load_set_inputs::{
    job_catalog, resources, round_trips_allowed,
};
use crate::graph::_helpers::python_nodes::python_node_graph::explicit_python_node_graph;
use crate::graph::_helpers::python_nodes::python_selection::selection_graph;
use crate::graph::main::project::project_graph::project_graph;
use crate::graph::models::{NativeProjectGraph, ResourceRow};
use crate::graph::types::SourceLoader;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyDict;
use sqlbuild_analysis::graph::models::JobSelection;
use sqlbuild_analysis::node_set_dependencies::main::resolve_load_sets::resolve_load_sets as resolve_sets;
use sqlbuild_analysis::node_set_dependencies::models::{GraphNode, NodeSetDependency};
use sqlbuild_analysis::python_selection::models::{PythonSelectionGraph, SqlSelectionGraph};
use sqlbuild_python_base::boundary::main::compiler_guard::compiler_guard;
use sqlbuild_selector_syntax::selector::errors::SelectorError;

/// Each load's sets as end nodes, in the order of `loads`, over the models, sources, seeds and functions in `fields`.
pub fn resolve_load_sets(
    (discovered, fields): (&Bound<'_, PyAny>, &Bound<'_, PyDict>),
    loads: &[(String, Vec<NodeSetDependency>)],
) -> PyResult<Vec<Result<Vec<Vec<GraphNode>>, SelectorError>>> {
    let (rows, sources): (Vec<ResourceRow>, Vec<SourceLoader>) = resources(fields)?;
    let native: NativeProjectGraph = project_graph(rows)?;
    let python: PythonSelectionGraph = selection_graph(&explicit_python_node_graph(discovered)?)?;
    let catalog: BTreeMap<String, JobSelection> = job_catalog(discovered)?;
    let sql: SqlSelectionGraph<'_> = SqlSelectionGraph {
        graph: native.graph(),
        sources: &sources,
        loads: &[],
        allow_warehouse_round_trips: round_trips_allowed(fields)?,
    };
    compiler_guard(|| {
        Ok(loads
            .iter()
            .map(|(load, sets)| resolve_sets((sql, &python), (load, sets), &catalog))
            .collect())
    })
}
