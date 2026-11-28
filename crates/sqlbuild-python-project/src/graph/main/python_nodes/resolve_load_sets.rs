//! Loads' `job:` and `tag:` dependencies, resolved over the resources a compile has assembled so far.

use std::collections::BTreeMap;

use crate::graph::_helpers::project::record_rows::{
    DescribeResource, function_tags, model_tags, resource_rows, seed_tags, source_tags,
};
use crate::graph::_helpers::python_nodes::python_node_graph::explicit_python_node_graph;
use crate::graph::_helpers::python_nodes::python_selection::selection_graph;
use crate::graph::main::project::project_graph::project_graph;
use crate::graph::models::{NativeProjectGraph, ResourceRow};
use crate::job_settings::main::declared_jobs::declared_jobs;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_analysis::graph::errors::SelectorError;
use sqlbuild_analysis::graph::models::JobSelection;
use sqlbuild_analysis::node_set_dependencies::main::resolve_load_sets::resolve_load_sets as resolve_sets;
use sqlbuild_analysis::node_set_dependencies::models::{GraphNode, NodeSetDependency};
use sqlbuild_analysis::python_selection::models::{PythonSelectionGraph, SqlSelectionGraph};
use sqlbuild_python_base::boundary::main::compiler_guard::compiler_guard;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Each load's sets as end nodes, in the order of `loads`, over the models, sources, seeds and functions in `fields`.
pub fn resolve_load_sets(
    (discovered, fields): (&Bound<'_, PyAny>, &Bound<'_, PyDict>),
    loads: &[(String, Vec<NodeSetDependency>)],
) -> PyResult<Vec<Result<Vec<Vec<GraphNode>>, SelectorError>>> {
    let mut rows: Vec<ResourceRow> = Vec::new();
    let mut sources: Vec<(String, Option<String>)> = Vec::new();
    let collections: [(&str, DescribeResource); 4] = [
        ("models", model_tags),
        ("sources", source_tags),
        ("seeds", seed_tags),
        ("functions", function_tags),
    ];
    for (collection, describe) in collections {
        let Some(resources) = fields.get_item(collection)? else {
            continue;
        };
        rows.extend(resource_rows(&resources, describe)?);
        if collection == "sources" {
            for source in resources.try_iter()? {
                let source: Bound<'_, PyAny> = source?;
                sources.push((
                    native_field(&source, "name")?.extract()?,
                    native_field(&source, "source_entry")?
                        .getattr("loader")?
                        .extract()?,
                ));
            }
        }
    }
    let native: NativeProjectGraph = project_graph(rows)?;
    let python: PythonSelectionGraph = selection_graph(&explicit_python_node_graph(discovered)?)?;
    let project_dir: Bound<'_, PyAny> = native_field(discovered, "project_dir")?;
    let catalog: BTreeMap<String, JobSelection> = if project_dir.is_none() {
        BTreeMap::new()
    } else {
        declared_jobs(&project_dir)?
    };
    let allow_warehouse_round_trips: bool = match fields.get_item("settings")? {
        Some(settings) => native_field(&settings, "allow_warehouse_round_trips")?.extract()?,
        None => false,
    };
    let sql: SqlSelectionGraph<'_> = SqlSelectionGraph {
        graph: native.graph(),
        sources: &sources,
        loads: &[],
        allow_warehouse_round_trips,
    };
    compiler_guard(|| {
        Ok(loads
            .iter()
            .map(|(load, sets)| resolve_sets((sql, &python), (load, sets), &catalog))
            .collect())
    })
}
