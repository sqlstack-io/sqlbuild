//! Python node and unified SQL/Python selector resolution, and the Python node graph indexes.

use crate::graph::constants::CHECK_KIND;
use crate::graph::main::python_nodes::python_node_names::python_node_names;
use sqlbuild_python_base::positional_record;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use dagnet_selector_syntax::selector::errors::SelectorError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyFrozenSet;
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_analysis::python_selection::main::attach_python_jobs_once::attach_python_jobs_once;
use sqlbuild_analysis::python_selection::main::python_node_graph_indexes::python_node_graph_indexes as graph_indexes;
use sqlbuild_analysis::python_selection::main::resolve_python_sql_nodes::resolve_python_sql_nodes;
use sqlbuild_analysis::python_selection::main::resolve_python_sql_run_selection::resolve_python_sql_run_selection as run_selection;
use sqlbuild_analysis::python_selection::models::{
    InventoryIndexes, InventoryNode, PythonSelectionGraph, PythonSelectionNode, RunSelection,
    SqlSelectionGraph,
};

use crate::graph::models::{CompiledProjectGraph, NativeProjectGraph, PythonAwareSelection};
use crate::group_plan::constants::JOB_SELECTION_RESOLUTIONS;
use crate::group_plan::main::group_job_resolutions::group_job_resolutions;
use crate::job_settings::main::needed_jobs::needed_jobs;
use crate::planner_selection::main::graph_with_audits_and_runs::graph_with_audits_and_runs;
use dagnet_selector_syntax::selector::constants::AUDIT_KIND;
use sqlbuild_python_base::boundary::main::compiler_guard::compiler_guard;
use sqlbuild_python_base::compile_driver::main::count_stage::count_stage;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_items::mapping_items;
use sqlbuild_python_base::records::types::ErrorId;

type NameRows = Vec<(String, Vec<String>)>;
positional_record! {
    extract;
    /// `(name, tags, POSIX relative path, upstream node names)` of one discovered node.
    pub(crate) struct InventoryRow {
        name: String,
        tags: Vec<String>,
        relative_path: String,
        upstream: Vec<String>,
    }
}

positional_record! {
    into;
    /// `(edges, upstream, downstream, tags, paths)` in Python's dict order.
    pub(crate) struct IndexesRow {
        edges: Vec<(String, String)>,
        upstream: NameRows,
        downstream: NameRows,
        tags: NameRows,
        paths: Vec<(String, String)>,
    }
}

/// The `PlannerInputError` Python raises for a selector failure.
pub(crate) fn planner_error(py: Python<'_>, error: SelectorError) -> PyErr {
    new_error(
        py,
        ErrorId::PlannerInput,
        &error.message,
        (Some(error.code), error.help.as_deref()),
    )
}

fn strings(values: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    values.try_iter()?.map(|value| value?.extract()).collect()
}

/// A `dict[str, Iterable[str]]` as rows in dict order.
fn name_rows(mapping: &Bound<'_, PyAny>) -> PyResult<NameRows> {
    let mut rows: NameRows = Vec::new();
    for item in mapping_items(mapping)?.try_iter()? {
        let item: Bound<'_, PyAny> = item?;
        rows.push((item.get_item(0)?.extract()?, strings(&item.get_item(1)?)?));
    }
    Ok(rows)
}

/// The `(kind, name)` keys of the SQL resources a Python node reads, in authored order.
pub(crate) fn sql_deps(node: &Bound<'_, PyAny>) -> PyResult<Vec<ObjectKey>> {
    let mut sql_deps: Vec<ObjectKey> = Vec::new();
    for reference in native_field(node, "sql_deps")?.try_iter()? {
        let reference: Bound<'_, PyAny> = reference?;
        sql_deps.push((
            native_field(&reference, "kind")?
                .getattr("value")?
                .extract()?,
            native_field(&reference, "name")?.extract()?,
        ));
    }
    Ok(sql_deps)
}

fn selection_node(node: &Bound<'_, PyAny>) -> PyResult<PythonSelectionNode> {
    Ok(PythonSelectionNode {
        name: native_field(node, "name")?.extract()?,
        kind: native_field(node, "kind")?.getattr("value")?.extract()?,
        sql_deps: sql_deps(node)?,
    })
}

/// A `PythonNodeGraph` as the native selection graph.
pub(crate) fn selection_graph(graph: &Bound<'_, PyAny>) -> PyResult<PythonSelectionGraph> {
    Ok(PythonSelectionGraph {
        nodes: native_field(graph, "nodes")?
            .try_iter()?
            .map(|node| selection_node(&node?))
            .collect::<PyResult<_>>()?,
        upstream: name_rows(&native_field(graph, "upstream_deps")?)?,
        downstream: name_rows(&native_field(graph, "downstream_deps")?)?,
        tags: name_rows(&native_field(graph, "tag_index")?)?,
        paths: native_field(graph, "path_index")?
            .call_method0("items")?
            .try_iter()?
            .map(|item| item?.extract())
            .collect::<PyResult<_>>()?,
    })
}

/// `(name, loader)` of every source in the compiled project.
pub(crate) fn project_sources(
    project: &Bound<'_, PyAny>,
) -> PyResult<Vec<(String, Option<String>)>> {
    source_loaders(&native_field(project, "sources")?)
}

/// `(name, loader)` of each of `sources`, the loader that fills it if one does.
pub(crate) fn source_loaders(
    sources: &Bound<'_, PyAny>,
) -> PyResult<Vec<(String, Option<String>)>> {
    sources
        .try_iter()?
        .map(|source| {
            let source: Bound<'_, PyAny> = source?;
            Ok((
                native_field(&source, "name")?.extract()?,
                native_field(&source, "source_entry")?
                    .getattr("loader")?
                    .extract()?,
            ))
        })
        .collect()
}

/// `(load name, Python deps)` of each compiled load that depends on Python nodes.
pub(crate) fn project_load_deps(
    project: &Bound<'_, PyAny>,
) -> PyResult<Vec<(String, Vec<String>)>> {
    let mut loads: Vec<(String, Vec<String>)> = Vec::new();
    for load in native_field(project, "loads")?.try_iter()? {
        let load: Bound<'_, PyAny> = load?;
        let deps: Vec<String> = native_field(&load, "python_deps")?.extract()?;
        if !deps.is_empty() {
            loads.push((native_field(&load, "name")?.extract()?, deps));
        }
    }
    Ok(loads)
}

/// `[settings] allow_warehouse_round_trips` of a compiled project.
pub(crate) fn allows_round_trips(project: &Bound<'_, PyAny>) -> PyResult<bool> {
    native_field(
        &native_field(project, "settings")?,
        "allow_warehouse_round_trips",
    )?
    .extract()
}

/// The Python node names `select` minus `exclude` resolve to; every node when unselected.
#[pyfunction]
#[pyo3(signature = (*, graph, select, exclude))]
pub(crate) fn resolve_python_node_selection<'py>(
    graph: &Bound<'py, PyAny>,
    select: Vec<String>,
    exclude: Vec<String>,
) -> PyResult<Bound<'py, PyFrozenSet>> {
    python_node_names(graph, (select, exclude))
}

impl<'g> PythonAwareSelection<'g> {
    /// The graph of `lineage` with the audits and past runs `selectors` name, then the jobs they need over `python_graph`, attached.
    pub fn new(
        (project_graph, lineage): (&Bound<'_, CompiledProjectGraph>, &'g NativeProjectGraph),
        python_graph: &Bound<'_, PyAny>,
        selectors: &[String],
    ) -> PyResult<Self> {
        let py: Python<'_> = project_graph.py();
        let native: &'g ProjectGraph = lineage.graph();
        let sources: Vec<(String, Option<String>)> =
            project_sources(project_graph.get().project(py))?;
        let allow_warehouse_round_trips: bool =
            allows_round_trips(project_graph.get().project(py))?;
        let loads: Vec<(String, Vec<String>)> = project_load_deps(project_graph.get().project(py))?;
        let nodes: PythonSelectionGraph = selection_graph(python_graph)?;
        let node_names: Vec<&str> = nodes.nodes.iter().map(|node| node.name.as_str()).collect();
        let audited: Cow<'g, ProjectGraph> =
            match graph_with_audits_and_runs(project_graph.get().project(py), native, selectors)? {
                Ok(audited) => audited,
                Err(error) => return Err(planner_error(py, error)),
            };
        let graph: Cow<'g, ProjectGraph> = match needed_jobs(py, &audited, selectors, &node_names)?
        {
            Some(catalog) => {
                let resolved = group_job_resolutions(lineage, &nodes);
                let before: usize = resolved.borrow().len();
                let attached: ProjectGraph = attach_python_jobs_once(
                    SqlSelectionGraph {
                        graph: &audited,
                        sources: &sources,
                        loads: &loads,
                        allow_warehouse_round_trips,
                    },
                    &nodes,
                    catalog,
                    &resolved,
                );
                let resolutions: usize = resolved.borrow().len() - before;
                count_stage(py, JOB_SELECTION_RESOLUTIONS, resolutions as u64)?;
                Cow::Owned(attached)
            }
            None => audited,
        };
        Ok(Self {
            graph,
            sources,
            loads,
            allow_warehouse_round_trips,
            nodes,
        })
    }

    /// The graph with the needed jobs attached.
    pub fn graph(&self) -> &ProjectGraph {
        &self.graph
    }

    /// Each Python check's key with the keys of the Python nodes it checks, which it runs with.
    pub fn checked_nodes(&self) -> BTreeMap<ObjectKey, Vec<ObjectKey>> {
        let kinds: BTreeMap<&str, &str> = self
            .nodes
            .nodes
            .iter()
            .map(|node| (node.name.as_str(), node.kind.as_str()))
            .collect();
        let key = |name: &str| Some((kinds.get(name)?.to_string(), name.to_owned()));
        let mut checked: BTreeMap<ObjectKey, Vec<ObjectKey>> = BTreeMap::new();
        for (name, deps) in &self.nodes.upstream {
            if kinds.get(name.as_str()) == Some(&CHECK_KIND) {
                checked.insert(
                    (CHECK_KIND.to_owned(), name.clone()),
                    deps.iter().filter_map(|dep| key(dep)).collect(),
                );
            }
        }
        checked
    }

    /// The SQL keys and Python node `(kind, name)` keys `select` minus `exclude` resolve to.
    pub fn resolve_keys(
        &self,
        select: &[String],
        exclude: &[String],
    ) -> Result<BTreeSet<ObjectKey>, SelectorError> {
        let RunSelection {
            sql_keys,
            python_node_names,
        } = self.resolve(select, exclude)?;
        let kinds: BTreeMap<&str, &str> = self
            .nodes
            .nodes
            .iter()
            .map(|node| (node.name.as_str(), node.kind.as_str()))
            .collect();
        let mut keys: BTreeSet<ObjectKey> = sql_keys.into_iter().collect();
        for name in python_node_names {
            if let Some(kind) = kinds.get(name.as_str()) {
                keys.insert(((*kind).to_owned(), name));
            }
        }
        Ok(keys)
    }

    fn sql(&self) -> SqlSelectionGraph<'_> {
        SqlSelectionGraph {
            graph: &self.graph,
            sources: &self.sources,
            loads: &self.loads,
            allow_warehouse_round_trips: self.allow_warehouse_round_trips,
        }
    }

    /// The SQL keys and Python node names `select` minus `exclude` resolve to; audits are left to the planner, which reads them by name.
    pub fn resolve(
        &self,
        select: &[String],
        exclude: &[String],
    ) -> Result<RunSelection, SelectorError> {
        let mut selection = run_selection(self.sql(), &self.nodes, select, exclude)?;
        selection.sql_keys.retain(|key| key.0 != AUDIT_KIND);
        Ok(selection)
    }

    /// The SQL keys, audits included, and Python node names, checks included, that `select` minus `exclude` name; nothing is refused for being unrunnable.
    pub fn resolve_nodes(
        &self,
        select: &[String],
        exclude: &[String],
    ) -> Result<RunSelection, SelectorError> {
        resolve_python_sql_nodes(self.sql(), &self.nodes, select, exclude)
    }
}

/// `(sql keys, python node names)` run selectors resolve to across SQL resources and Python nodes.
#[pyfunction]
#[pyo3(signature = (*, project_graph, python_graph, select, exclude))]
pub(crate) fn resolve_python_sql_run_selection(
    project_graph: &Bound<'_, PyAny>,
    python_graph: &Bound<'_, PyAny>,
    select: Vec<String>,
    exclude: Vec<String>,
) -> PyResult<(Vec<ObjectKey>, Vec<String>)> {
    let selection: RunSelection =
        resolve_over(project_graph, python_graph, (&select, &exclude), false)?;
    Ok((selection.sql_keys, selection.python_node_names))
}

/// What `select` minus `exclude` name over `project_graph` and `python_graph`: every node, audits and checks included, when `nodes`, else what a run builds.
pub(crate) fn resolve_over(
    project_graph: &Bound<'_, PyAny>,
    python_graph: &Bound<'_, PyAny>,
    (select, exclude): (&[String], &[String]),
    nodes: bool,
) -> PyResult<RunSelection> {
    let py: Python<'_> = project_graph.py();
    let project_graph: &Bound<'_, CompiledProjectGraph> = project_graph.cast()?;
    let native: &Bound<'_, NativeProjectGraph> = project_graph.get().native(py);
    let selectors: Vec<String> = select.iter().chain(exclude).cloned().collect();
    let resolution =
        PythonAwareSelection::new((project_graph, native.get()), python_graph, &selectors)?;
    compiler_guard(|| {
        Ok(if nodes {
            resolution.resolve_nodes(select, exclude)
        } else {
            resolution.resolve(select, exclude)
        })
    })?
    .map_err(|error| planner_error(py, error))
}

/// The dependency edges, adjacency, tag and path indexes of discovered Python nodes.
#[pyfunction]
pub(crate) fn python_node_graph_indexes(nodes: Vec<InventoryRow>) -> PyResult<IndexesRow> {
    compiler_guard(|| {
        let nodes: Vec<InventoryNode> = nodes
            .into_iter()
            .map(
                |InventoryRow {
                     name,
                     tags,
                     relative_path,
                     upstream,
                 }| InventoryNode {
                    name,
                    tags,
                    relative_path,
                    upstream,
                },
            )
            .collect();
        let InventoryIndexes {
            edges,
            upstream,
            downstream,
            tags,
            paths,
        } = graph_indexes(&nodes);
        Ok(IndexesRow {
            edges,
            upstream,
            downstream,
            tags,
            paths,
        })
    })
}
