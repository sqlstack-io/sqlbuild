//! Planner selector parsing and resolution over native project graphs, raising `PlannerInputError`.

use std::borrow::Cow;

use crate::job_settings::main::graph_with_jobs::graph_with_jobs;
use crate::planner_selection::_helpers::past_runs::with_audits_and_runs;
use crate::planner_selection::main::py_strings::py_strings;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::PyFrozenSet;
use pyo3::types::PyString;
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::graph::main::resolve_selectors::resolve_selectors;
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_selector_syntax::selector::constants::AUDIT_KIND;
use sqlbuild_selector_syntax::selector::errors::SelectorError;

use crate::graph::main::project::graph_from_view_mappings::graph_from_view_mappings;
use crate::graph::models::GraphViewMappings;
use crate::graph::models::KeyCache;
use crate::graph::models::NativeProjectGraph;
use crate::planner_selection::models::Carrier;
use sqlbuild_python_base::boundary::models::KeywordArguments;

pub(crate) const VIEW_OPTIONS: &[&str] = &[
    "all_keys",
    "upstream_deps",
    "downstream_deps",
    "tag_index",
    "path_index",
];

pub(crate) fn graph_names(graph: &ProjectGraph) -> Vec<String> {
    graph.names.iter().map(|(name, _)| name.clone()).collect()
}

pub(crate) fn selected<'py>(
    carrier: &Carrier<'py>,
    outcome: Result<Vec<ObjectKey>, SelectorError>,
) -> PyResult<Bound<'py, PyFrozenSet>> {
    let keys: Vec<ObjectKey> = outcome.map_err(|error| carrier.error(error))?;
    compiled_keys(carrier.py(), &keys)
}

fn compiled_keys<'py>(py: Python<'py>, keys: &[ObjectKey]) -> PyResult<Bound<'py, PyFrozenSet>> {
    PyFrozenSet::new(py, KeyCache::new(py)?.keys(keys)?)
}

/// [`resolved`] where the past runs the selectors name can be selected, less the audits they ran; `audit:` is refused, as for a command that runs no audits.
pub(crate) fn resolved_with_runs<'py>(
    project: &Bound<'py, PyAny>,
    graph: &ProjectGraph,
    selectors: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyFrozenSet>> {
    let nodes: Vec<ObjectKey> = resolve_graph_keys(Some(project), graph, selectors, false)?
        .into_iter()
        .filter(|key| key.0 != AUDIT_KIND)
        .collect();
    compiled_keys(project.py(), &nodes)
}

pub(crate) fn resolved<'py>(
    graph: &ProjectGraph,
    (select, exclude): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyFrozenSet>> {
    compiled_keys(
        select.py(),
        &resolve_graph_keys(None, graph, (select, exclude), false)?,
    )
}

pub(crate) fn view_graph(mappings: GraphViewMappings<'_, '_>) -> PyResult<NativeProjectGraph> {
    graph_from_view_mappings(mappings)
}

pub(crate) fn arguments_graph(arguments: &KeywordArguments<'_>) -> PyResult<NativeProjectGraph> {
    view_graph(GraphViewMappings {
        all_keys: &arguments.value("all_keys")?,
        upstream: &arguments.value("upstream_deps")?,
        downstream: &arguments.value("downstream_deps")?,
        tag_index: &arguments.value("tag_index")?,
        path_index: &arguments.value("path_index")?,
    })
}

/// Resolve graph keys for native planning without building a public frozenset; with `project`, the past runs the selectors name can be selected too, by the selectors or by a job's own, and with `select_audits` its audits.
pub(crate) fn resolve_graph_keys<'py>(
    project: Option<&Bound<'py, PyAny>>,
    graph: &ProjectGraph,
    (select, exclude): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    select_audits: bool,
) -> PyResult<Vec<ObjectKey>> {
    let py: Python<'py> = select.py();
    let select: Vec<Bound<'py, PyString>> = py_strings(select)?;
    let exclude: Vec<Bound<'py, PyString>> = py_strings(exclude)?;
    let texts: Vec<Bound<'py, PyString>> = select.iter().chain(&exclude).cloned().collect();
    let carrier: Carrier<'py> = Carrier::new(py, &texts, || Ok(graph_names(graph)))?;
    let (select, exclude) = (carrier.send_all(&select)?, carrier.send_all(&exclude)?);
    let all: Vec<String> = select.iter().chain(&exclude).cloned().collect();
    let graph = match project {
        Some(project) => {
            let mut graph = with_audits_and_runs(project, graph, &all)?
                .map_err(|error| carrier.error(error))?;
            if !select_audits && graph.audits.is_some() {
                graph.to_mut().audits = None;
            }
            graph
        }
        None => Cow::Borrowed(graph),
    };
    let graph = graph_with_jobs(py, &graph, &all, &[])?;
    resolve_selectors(&graph, &select, &exclude).map_err(|error| carrier.error(error))
}
