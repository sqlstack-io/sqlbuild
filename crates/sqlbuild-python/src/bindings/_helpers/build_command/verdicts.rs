//! The build's verdicts: one execution graph over its SQL and Python nodes, what each completed node
//! decided, and whether a node runs.

use std::collections::HashMap;
use std::sync::Mutex;

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use pyo3::{pyclass, pymethods};
use sqlbuild_core::execution_graph::main::execution_graph::execution_graph;
use sqlbuild_core::execution_graph::main::record_outcome::record_outcome;
use sqlbuild_core::execution_graph::main::skip_reason::skip_reason;
use sqlbuild_core::execution_graph::main::verdict::verdict;
use sqlbuild_core::execution_graph::models::{
    ExecutionGraph, Outcome, Outcomes, SkipCause, Verdict,
};
use sqlbuild_python_base::build_command::main::frozenset::frozenset;
use sqlbuild_python_base::build_command::main::tuple::tuple;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

const SUCCESS_STATUS: &str = "success";
const FAILED_STATUS: &str = "failed";
const SOFT_SKIP_MODE: &str = "soft";

/// How a completed node ended, as far as the nodes downstream of it are concerned.
#[pyclass(
    module = "sqlbuild._native",
    frozen,
    eq,
    eq_int,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum NodeOutcome {
    #[pyo3(name = "SUCCEEDED")]
    Succeeded,
    #[pyo3(name = "FAILED")]
    Failed,
    #[pyo3(name = "NOT_RUN")]
    NotRun,
    #[pyo3(name = "KEPT")]
    Kept,
}

impl From<NodeOutcome> for Outcome {
    fn from(outcome: NodeOutcome) -> Self {
        match outcome {
            NodeOutcome::Succeeded => Self::Succeeded,
            NodeOutcome::Failed => Self::Failed,
            NodeOutcome::NotRun => Self::NotRun,
            NodeOutcome::Kept => Self::Kept,
        }
    }
}

/// Each round-trip loader's gating upstream Python nodes, each marked when it is on the frontier.
pub(crate) type LoaderGates = HashMap<String, Vec<(String, bool)>>;

/// The one decision of whether each node of a build runs, given what its upstream nodes did.
#[pyclass(module = "sqlbuild._native", frozen)]
pub(crate) struct BuildVerdicts {
    graph: ExecutionGraph,
    outcomes: Mutex<Outcomes>,
    /// Each SQL node's plan key, by its graph id.
    keys: HashMap<String, Py<PyAny>>,
    /// The graph ids a Python node's result records to: a loader's source loads, else its own node.
    python_ids: HashMap<String, Vec<String>>,
}

impl BuildVerdicts {
    /// The verdicts over `plan`'s SQL nodes and, with Python, the Python graph's nodes, `depends_on`
    /// included, each loader one node with the source loads it runs, and the round-trip loaders' gates.
    pub(crate) fn build(
        plan: &Bound<'_, PyAny>,
        python: Option<(&Bound<'_, PyAny>, &LoaderGates)>,
    ) -> PyResult<Self> {
        let mut keys: HashMap<String, Py<PyAny>> = HashMap::new();
        let mut edges: Vec<(String, String)> = Vec::new();
        let upstream_deps: Bound<'_, PyDict> = native_field(plan, "upstream_deps")?.cast_into()?;
        for (key, upstreams) in upstream_deps.iter() {
            let id: String = sql_id(&key)?;
            for upstream in upstreams.try_iter()? {
                let upstream: Bound<'_, PyAny> = upstream?;
                let upstream_id: String = sql_id(&upstream)?;
                keys.entry(upstream_id.clone())
                    .or_insert_with(|| upstream.unbind());
                edges.push((upstream_id, id.clone()));
            }
            keys.entry(id).or_insert_with(|| key.unbind());
        }
        for key in native_field(plan, "execution_order")?.try_iter()? {
            let key: Bound<'_, PyAny> = key?;
            keys.entry(sql_id(&key)?).or_insert_with(|| key.unbind());
        }
        let mut checks: Vec<(String, String)> = Vec::new();
        for entry in native_field(plan, "test_entries")?.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            let test: String = sql_id(&native_field(&entry, "key")?)?;
            for checked in native_field(&entry, "scope_deps")?.try_iter()? {
                checks.push((test.clone(), sql_id(&checked?)?));
            }
        }
        let mut python_ids: HashMap<String, Vec<String>> = HashMap::new();
        for entry in native_field(plan, "source_load_entries")?.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            python_ids
                .entry(native_field(&entry, "loader")?.extract()?)
                .or_default()
                .push(sql_id(&native_field(&entry, "key")?)?);
        }
        let mut gates: Vec<(String, String, bool)> = Vec::new();
        let mut nodes: Vec<String> = keys.keys().cloned().collect();
        if let Some((graph, loader_gates)) = python {
            for node in native_field(graph, "nodes")?.try_iter()? {
                let node: Bound<'_, PyAny> = node?;
                let name: String = native_field(&node, "name")?.extract()?;
                let kind: String = native_field(&node, "kind")?.str()?.extract()?;
                let ids: &mut Vec<String> = python_ids.entry(name.clone()).or_default();
                if ids.is_empty() {
                    ids.push(format!("{kind}:{name}"));
                }
            }
            nodes.extend(python_ids.values().flatten().cloned());
            for node in native_field(graph, "nodes")?.try_iter()? {
                let node: Bound<'_, PyAny> = node?;
                let name: String = native_field(&node, "name")?.extract()?;
                for reference in native_field(&node, "sql_deps")?.try_iter()? {
                    let reference: Bound<'_, PyAny> = reference?;
                    let kind: String = native_field(&reference, "kind")?.str()?.extract()?;
                    let upstream: String =
                        format!("{kind}:{}", native_field(&reference, "name")?.str()?);
                    edges.extend(ids_of(&python_ids, &name).map(|id| (upstream.clone(), id)));
                }
            }
            let upstream_deps: Bound<'_, PyDict> =
                native_field(graph, "upstream_deps")?.cast_into()?;
            for (name, upstreams) in upstream_deps.iter() {
                let name: String = name.extract()?;
                for upstream in upstreams.try_iter()? {
                    let upstream: String = upstream?.extract()?;
                    for up in ids_of(&python_ids, &upstream) {
                        edges.extend(ids_of(&python_ids, &name).map(|id| (up.clone(), id)));
                    }
                }
            }
            for (loader, loader_gates) in loader_gates {
                for (gate, frontier) in loader_gates {
                    for gate_id in ids_of(&python_ids, gate) {
                        gates.extend(
                            ids_of(&python_ids, loader).map(|id| (id, gate_id.clone(), *frontier)),
                        );
                    }
                }
            }
        }
        for entry in native_field(plan, "load_entries")?.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            let load: String = sql_id(&native_field(&entry, "key")?)?;
            for dependency in native_field(&entry, "python_deps")?.extract::<Vec<String>>()? {
                edges.extend(ids_of(&python_ids, &dependency).map(|id| (id, load.clone())));
            }
        }
        let graph: ExecutionGraph = execution_graph(nodes, edges, checks, gates);
        let outcomes: Outcomes = Outcomes::for_graph(&graph);
        Ok(Self {
            graph,
            outcomes: Mutex::new(outcomes),
            keys,
            python_ids,
        })
    }

    /// Record a Python node's result, or a load result ingress ran, by how it ended.
    pub(crate) fn record_python(&self, result: &Bound<'_, PyAny>) -> PyResult<()> {
        let status: String = native_field(result, "status")?.str()?.extract()?;
        let skip_mode: Bound<'_, PyAny> = native_field(result, "skip_mode")?;
        let outcome: Outcome = match status.as_str() {
            SUCCESS_STATUS => Outcome::Succeeded,
            FAILED_STATUS => Outcome::Failed,
            _ if !skip_mode.is_none()
                && skip_mode.str()?.extract::<String>()? == SOFT_SKIP_MODE =>
            {
                Outcome::Kept
            }
            _ => Outcome::NotRun,
        };
        let mut ids: Vec<String> = Vec::new();
        if result.hasattr("source_name")? {
            ids.push(format!(
                "source:{}",
                native_field(result, "source_name")?.str()?
            ));
            let loader: String = native_field(result, "loader_name")?.extract()?;
            ids.extend(ids_of(&self.python_ids, &loader));
        } else {
            let name: String = native_field(result, "node_name")?.extract()?;
            ids.extend(ids_of(&self.python_ids, &name));
        }
        for id in ids {
            self.record_id(&id, outcome)?;
        }
        Ok(())
    }

    fn record_id(&self, id: &str, outcome: Outcome) -> PyResult<Vec<String>> {
        let mut outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
        let (next, newly) =
            record_outcome(&self.graph, std::mem::take(&mut *outcomes), id, outcome);
        *outcomes = next;
        Ok(newly)
    }

    fn verdict_of(&self, key: &Bound<'_, PyAny>) -> PyResult<Verdict> {
        let outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
        Ok(verdict(&self.graph, &outcomes, &sql_id(key)?))
    }

    /// The plan keys of SQL nodes whose recorded state `keep` accepts.
    fn keys_where<'py>(
        &self,
        py: Python<'py>,
        keep: impl Fn(&Outcomes, usize) -> bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
        let mut keys: Vec<Bound<'py, PyAny>> = Vec::new();
        for (id, key) in &self.keys {
            if let Some(index) = self.graph.index_of(id)
                && keep(&outcomes, index)
            {
                keys.push(key.bind(py).clone());
            }
        }
        frozenset(py, &keys)
    }
}

#[pymethods]
impl BuildVerdicts {
    /// The verdicts over a plan's SQL nodes alone, for a build without Python nodes.
    #[staticmethod]
    fn for_plan(plan: &Bound<'_, PyAny>) -> PyResult<Self> {
        Self::build(plan, None)
    }

    /// Record how the SQL node `key` ended; returns the plan keys it newly holds back.
    fn record<'py>(
        &self,
        py: Python<'py>,
        key: &Bound<'py, PyAny>,
        outcome: &Bound<'py, NodeOutcome>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let newly: Vec<String> = self.record_id(&sql_id(key)?, (*outcome.get()).into())?;
        let keys: Vec<Bound<'py, PyAny>> = newly
            .iter()
            .filter_map(|id| self.keys.get(id).map(|key| key.bind(py).clone()))
            .collect();
        tuple(py, &keys)
    }

    /// Whether a recorded outcome upstream of `key` holds it back, so neither it nor its downstream run.
    fn holds(&self, key: &Bound<'_, PyAny>) -> PyResult<bool> {
        Ok(matches!(self.verdict_of(key)?, Verdict::Skip { .. }))
    }

    /// Why `key` does not run and how it is skipped, `hard` when held back and `soft` when what it
    /// last produced stands; None when it runs.
    fn skip(&self, key: &Bound<'_, PyAny>) -> PyResult<Option<(String, &'static str)>> {
        Ok(match self.verdict_of(key)? {
            Verdict::Run => None,
            Verdict::Skip { root, cause } => Some((skip_reason(name_of(&root), cause), "hard")),
            Verdict::Keep { root } => Some((
                skip_reason(name_of(&root), SkipCause::NotRun),
                SOFT_SKIP_MODE,
            )),
        })
    }

    /// The plan keys held back so far.
    fn held<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.keys_where(py, |outcomes, index| outcomes.held_at(index).is_some())
    }

    /// The plan keys recorded as failed or not run, so no relation of theirs was built.
    fn unbuilt<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.keys_where(py, |outcomes, index| {
            matches!(
                outcomes.ended_at(index),
                Some(Outcome::Failed | Outcome::NotRun)
            )
        })
    }
}

/// A plan key's graph id, `resource_type:name`.
fn sql_id(key: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(format!(
        "{}:{}",
        native_field(key, "resource_type")?.str()?,
        native_field(key, "name")?.str()?
    ))
}

/// The node name of the graph id `id`, `kind:name`.
fn name_of(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, name)| name)
}

/// The graph ids `name` records to; a name outside the Python graph has none.
fn ids_of<'a>(
    python_ids: &'a HashMap<String, Vec<String>>,
    name: &str,
) -> impl Iterator<Item = String> + 'a {
    python_ids.get(name).into_iter().flatten().cloned()
}

fn poisoned() -> pyo3::PyErr {
    PyRuntimeError::new_err("build verdicts lock poisoned")
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<BuildVerdicts>()?;
    module.add_class::<NodeOutcome>()
}
