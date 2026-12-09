//! The build's verdicts: one execution graph over its SQL and Python nodes, and whether each runs.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use pyo3::{pyclass, pymethods};
use sqlbuild_core::execution_graph::main::execution_graph::execution_graph;
use sqlbuild_core::execution_graph::main::record_outcome::record_outcome;
use sqlbuild_core::execution_graph::main::skip_reason::skip_reason;
use sqlbuild_core::execution_graph::main::unended_upstream::unended_upstream;
use sqlbuild_core::execution_graph::main::verdict::verdict;
use sqlbuild_core::execution_graph::models::{
    ExecutionGraph, Outcome, Outcomes, SkipCause, Verdict,
};
use sqlbuild_orchestration::group_outcomes::main::held_back::held_back;
use sqlbuild_orchestration::group_outcomes::models::{
    HeldBackNode, UpstreamNodeOutcome, UpstreamOutcome,
};
use sqlbuild_python_base::build_command::main::frozenset::frozenset;
use sqlbuild_python_base::build_command::main::tuple::tuple;
use sqlbuild_python_base::records::main::construct::new_object_key::new_object_key;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::compiled_project::constants::{HARD_SKIP_MODE, SOFT_SKIP_MODE};

const SUCCESS_STATUS: &str = "success";
const FAILED_STATUS: &str = "failed";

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

/// The edges, test checks, gates and any-of joins a build's graph is made of.
#[derive(Default)]
struct GraphParts {
    nodes: Vec<String>,
    edges: Vec<(String, String)>,
    checks: Vec<(String, String)>,
    gates: Vec<(String, String, bool)>,
    any_of: Vec<String>,
}

/// The one decision of whether each node of a build runs, given what its upstream nodes did.
#[pyclass(module = "sqlbuild._native", frozen)]
pub(crate) struct BuildVerdicts {
    graph: ExecutionGraph,
    outcomes: Mutex<Outcomes>,
    /// The graph ids of the plan's SQL nodes, `resource_type:name`.
    sql_ids: HashSet<String>,
    /// The graph ids of the SQL nodes this build runs: its execution order but the sources it reads as they stand.
    planned: HashSet<String>,
    /// The graph ids a Python node's result records to: a loader's source loads, else its own node.
    python_ids: HashMap<String, Vec<String>>,
    /// Where to ask whether a source's relation exists; none for a command without a plan.
    relations: Option<SourceRelations>,
    /// For each node an upstream member kept, the root its skip started from, which a node kept because of it names as one build does.
    kept_roots: Mutex<HashMap<String, String>>,
}

/// Whether the warehouse holds a source's relation, asked once per source, when a soft skip of its load first needs to know.
struct SourceRelations {
    adapter: Py<PyAny>,
    connection_config: Py<PyAny>,
    /// The plan's sources by name.
    sources: Py<PyAny>,
    known: Mutex<HashMap<String, bool>>,
}

impl SourceRelations {
    fn exists(&self, py: Python<'_>, name: &str) -> PyResult<bool> {
        if let Some(&known) = self.known.lock().map_err(|_| poisoned())?.get(name) {
            return Ok(known);
        }
        let found: bool = match self.sources.bind(py).get_item(name).ok() {
            Some(entry) => {
                let table: Bound<'_, PyAny> = native_field(&entry, "table")?;
                let kwargs: Bound<'_, PyDict> = PyDict::new(py);
                kwargs.set_item("database", native_field(&entry, "database")?)?;
                kwargs.set_item("schema", native_field(&entry, "schema")?)?;
                kwargs.set_item(
                    "name",
                    if table.is_truthy()? {
                        table
                    } else {
                        native_field(&entry, "name")?
                    },
                )?;
                let adapter: &Bound<'_, PyAny> = self.adapter.bind(py);
                let connection: Bound<'_, PyAny> =
                    adapter.call_method1("connect", (self.connection_config.bind(py),))?;
                kwargs.set_item("connection", &connection)?;
                let found = adapter.call_method("relation_exists", (), Some(&kwargs));
                let closed = adapter.call_method1("close", (connection,));
                let found: bool = found?.is_truthy()?;
                closed?;
                found
            }
            None => false,
        };
        self.known
            .lock()
            .map_err(|_| poisoned())?
            .insert(name.to_owned(), found);
        Ok(found)
    }
}

impl BuildVerdicts {
    /// The verdicts over `plan`'s SQL nodes and, given `python`, its Python nodes and loader gates, holding also each node `upstream` names, so `seed` can record them.
    pub(crate) fn build(
        plan: &Bound<'_, PyAny>,
        python: Option<(&Bound<'_, PyAny>, &LoaderGates)>,
        upstream: &[UpstreamOutcome],
    ) -> PyResult<Self> {
        let mut parts: GraphParts = GraphParts::default();
        let mut sql_ids: HashSet<String> = HashSet::new();
        let upstream_deps: Bound<'_, PyDict> = native_field(plan, "upstream_deps")?.cast_into()?;
        for (key, upstreams) in upstream_deps.iter() {
            let id: String = sql_id(&key)?;
            for upstream in upstreams.try_iter()? {
                let upstream: String = sql_id(&upstream?)?;
                sql_ids.insert(upstream.clone());
                parts.edges.push((upstream, id.clone()));
            }
            sql_ids.insert(id);
        }
        let mut planned: HashSet<String> = HashSet::new();
        for key in native_field(plan, "execution_order")?.try_iter()? {
            planned.insert(sql_id(&key?)?);
        }
        sql_ids.extend(planned.iter().cloned());
        let mut loaded: HashSet<String> = HashSet::new();
        for entry in native_field(plan, "test_entries")?.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            let test: String = sql_id(&native_field(&entry, "key")?)?;
            for checked in native_field(&entry, "scope_deps")?.try_iter()? {
                parts.checks.push((test.clone(), sql_id(&checked?)?));
            }
        }
        let mut python_ids: HashMap<String, Vec<String>> = HashMap::new();
        for entry in native_field(plan, "source_load_entries")?.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            let source: String = sql_id(&native_field(&entry, "key")?)?;
            loaded.insert(source.clone());
            python_ids
                .entry(native_field(&entry, "loader")?.extract()?)
                .or_default()
                .push(source);
        }
        planned.retain(|id| !id.starts_with("source:") || loaded.contains(id));
        if let Some((graph, loader_gates)) = python {
            (python_ids, parts) = python_parts(graph, loader_gates, python_ids, parts)?;
        }
        for entry in native_field(plan, "load_entries")?.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            let load: String = sql_id(&native_field(&entry, "key")?)?;
            for dependency in native_field(&entry, "python_deps")?.extract::<Vec<String>>()? {
                for id in ids_of(&python_ids, &dependency) {
                    parts.edges.push((id, load.clone()));
                }
            }
        }
        parts.nodes.extend(sql_ids.iter().cloned());
        let seeded = upstream.iter().flat_map(UpstreamOutcome::keys);
        parts.nodes.extend(seeded);
        Ok(Self::from_parts(parts, (sql_ids, planned), python_ids))
    }

    /// The verdicts over the Python graph `graph` alone.
    pub(crate) fn python_only(graph: &Bound<'_, PyAny>) -> PyResult<Self> {
        let (python_ids, parts) = python_parts(
            graph,
            &LoaderGates::new(),
            HashMap::new(),
            GraphParts::default(),
        )?;
        Ok(Self::from_parts(
            parts,
            (HashSet::new(), HashSet::new()),
            python_ids,
        ))
    }

    fn from_parts(
        parts: GraphParts,
        (sql_ids, planned): (HashSet<String>, HashSet<String>),
        python_ids: HashMap<String, Vec<String>>,
    ) -> Self {
        let graph: ExecutionGraph = execution_graph(
            parts.nodes,
            parts.edges,
            (parts.checks, parts.gates),
            parts.any_of,
        );
        let outcomes: Outcomes = Outcomes::for_graph(&graph);
        Self {
            graph,
            outcomes: Mutex::new(outcomes),
            sql_ids,
            planned,
            python_ids,
            relations: None,
            kept_roots: Mutex::new(HashMap::new()),
        }
    }

    /// These verdicts asking `adapter`, through `connection_config`, whether a source of `plan` stands when a soft skip of its load needs to know.
    pub(crate) fn reading_sources(
        mut self,
        plan: &Bound<'_, PyAny>,
        (adapter, connection_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    ) -> PyResult<Self> {
        self.relations = Some(SourceRelations {
            adapter: adapter.clone().unbind(),
            connection_config: connection_config.clone().unbind(),
            sources: native_field(plan, "source_map")?.unbind(),
            known: Mutex::new(HashMap::new()),
        });
        Ok(self)
    }

    /// Whether what the node `id` last produced still stands, so that a soft skip of it lets its readers run: for a load, whether the warehouse holds its source's relation, which a command without a plan, or a loader whose source the plan doesn't load, cannot ask and takes as missing; any other node's output stands.
    fn stands(&self, py: Python<'_>, id: &str) -> PyResult<bool> {
        match (id.split_once(':'), &self.relations) {
            (Some(("source", source)), Some(relations)) => relations.exists(py, source),
            (Some(("source" | "loader", _)), _) => Ok(false),
            _ => Ok(true),
        }
    }

    /// Record how the nodes of a group's upstream members ended, as one build of both would have recorded them, `python` naming the Python nodes this build runs; a node of this run's own selection is left for it to decide, while one another member ended stays as it ended even when this build's plan includes it. Returns each node the seeds hold back, with its root's member, why, and the chain from the root.
    pub(crate) fn seed(
        &self,
        py: Python<'_>,
        (upstream, selected): (&[UpstreamOutcome], &BTreeSet<String>),
        python: impl Iterator<Item = PyResult<String>>,
    ) -> PyResult<Vec<HeldBackNode>> {
        let mut runs: HashSet<String> = self.planned.clone();
        for name in python {
            runs.extend(ids_of(&self.python_ids, &name?));
        }
        let mut seeds: Vec<UpstreamOutcome> = Vec::new();
        for seed in upstream {
            if selected.contains(&seed.node_key) {
                continue;
            }
            let mut seed: UpstreamOutcome = seed.clone();
            if seed.outcome == UpstreamNodeOutcome::Kept && !self.stands(py, &seed.node_key)? {
                seed.outcome = UpstreamNodeOutcome::NotRun;
            } else if let (UpstreamNodeOutcome::Kept, Some(root)) = (seed.outcome, &seed.root) {
                self.kept_roots
                    .lock()
                    .map_err(|_| poisoned())?
                    .insert(seed.node_key.clone(), root.node_key.clone());
            }
            seeds.push(seed);
        }
        let mut outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
        let own = runs.iter().map(String::as_str);
        let held;
        (*outcomes, held) = held_back(&self.graph, std::mem::take(&mut *outcomes), &seeds, own);
        Ok(held)
    }

    /// Record a Python node's result, or a load result ingress ran; one skipped softly keeps what it last produced.
    pub(crate) fn record_python(&self, result: &Bound<'_, PyAny>) -> PyResult<()> {
        let status: String = native_field(result, "status")?.str()?.extract()?;
        let skip_mode: Bound<'_, PyAny> = native_field(result, "skip_mode")?;
        let soft: bool =
            !skip_mode.is_none() && skip_mode.str()?.extract::<String>()? == SOFT_SKIP_MODE;
        let load: bool = result.hasattr("source_name")?;
        let outcome: Outcome = match status.as_str() {
            SUCCESS_STATUS => Outcome::Succeeded,
            FAILED_STATUS => Outcome::Failed,
            _ if soft => Outcome::Kept,
            _ => Outcome::NotRun,
        };
        let mut ids: Vec<String> = Vec::new();
        if load {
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
            self.record_id(result.py(), &id, outcome)?;
        }
        Ok(())
    }

    /// Record how the SQL node `key` ended.
    pub(crate) fn record_key(&self, key: &Bound<'_, PyAny>, outcome: NodeOutcome) -> PyResult<()> {
        self.record_id(key.py(), &sql_id(key)?, outcome.into())
            .map(drop)
    }

    /// Record how the node `id` ended; one kept is not run when what it last produced no longer stands.
    fn record_id(&self, py: Python<'_>, id: &str, outcome: Outcome) -> PyResult<Vec<String>> {
        let outcome: Outcome = if outcome == Outcome::Kept && !self.stands(py, id)? {
            Outcome::NotRun
        } else {
            outcome
        };
        let mut outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
        let (next, newly) =
            record_outcome(&self.graph, std::mem::take(&mut *outcomes), id, outcome);
        *outcomes = next;
        Ok(newly)
    }

    /// The verdict of the Python node `name` when it does not run, recording it as not run.
    fn decide_node(&self, py: Python<'_>, name: &str) -> PyResult<Option<Verdict>> {
        let ids: Vec<String> = ids_of(&self.python_ids, name);
        let mut first: Option<Verdict> = None;
        for id in &ids {
            let verdict: Verdict = self.verdict_at(id)?;
            if !matches!(verdict, Verdict::Run) {
                first = Some(verdict);
                break;
            }
        }
        let Some(verdict) = first else {
            return Ok(None);
        };
        for id in &ids {
            let kept: bool = matches!(verdict, Verdict::Keep { .. });
            let outcome: Outcome = if kept { Outcome::Kept } else { Outcome::NotRun };
            self.record_id(py, id, outcome)?;
        }
        Ok(Some(verdict))
    }

    fn verdict_of(&self, key: &Bound<'_, PyAny>) -> PyResult<Verdict> {
        self.verdict_at(&sql_id(key)?)
    }

    /// Whether the node `id` runs; one kept because of a node an upstream member kept names that node's root.
    fn verdict_at(&self, id: &str) -> PyResult<Verdict> {
        let decided: Verdict = {
            let outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
            verdict(&self.graph, &outcomes, id)
        };
        let Verdict::Keep { root } = decided else {
            return Ok(decided);
        };
        let kept_roots = self.kept_roots.lock().map_err(|_| poisoned())?;
        Ok(Verdict::Keep {
            root: kept_roots.get(&root).cloned().unwrap_or(root),
        })
    }

    /// The plan keys of the SQL nodes among `ids`.
    fn keys<'py, 'a>(
        &self,
        py: Python<'py>,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let mut keys: Vec<Bound<'py, PyAny>> = Vec::new();
        for id in ids {
            if let Some(key) = self.sql_ids.get(id).and_then(|id| id.split_once(':')) {
                keys.push(new_object_key(py, key)?);
            }
        }
        Ok(keys)
    }

    /// The plan keys of SQL nodes whose recorded state `keep` accepts.
    fn keys_where<'py>(
        &self,
        py: Python<'py>,
        keep: impl Fn(&Outcomes, usize) -> bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
        let mut ids: Vec<&str> = Vec::new();
        for id in &self.sql_ids {
            if let Some(index) = self.graph.index_of(id)
                && keep(&outcomes, index)
            {
                ids.push(id);
            }
        }
        frozenset(py, &self.keys(py, ids)?)
    }
}

#[pymethods]
impl BuildVerdicts {
    /// The verdicts over a plan's SQL nodes alone, for a build without Python nodes.
    #[staticmethod]
    fn for_plan(plan: &Bound<'_, PyAny>) -> PyResult<Self> {
        Self::build(plan, None, &[])
    }

    /// Record how the SQL node `key` ended; returns the plan keys it newly holds back.
    fn record<'py>(
        &self,
        py: Python<'py>,
        key: &Bound<'py, PyAny>,
        outcome: &Bound<'py, NodeOutcome>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let newly: Vec<String> = self.record_id(py, &sql_id(key)?, (*outcome.get()).into())?;
        tuple(py, &self.keys(py, newly.iter().map(String::as_str))?)
    }

    /// Whether a recorded outcome upstream of `key` holds it back, so neither it nor its downstream run.
    fn holds(&self, key: &Bound<'_, PyAny>) -> PyResult<bool> {
        Ok(matches!(self.verdict_of(key)?, Verdict::Skip { .. }))
    }

    /// Why `key` does not run, `hard` when held back and `soft` when what it last produced stands, and which node's outcome decided it, by graph id such as `model:orders`.
    fn skip(&self, key: &Bound<'_, PyAny>) -> PyResult<Option<(String, &'static str, String)>> {
        Ok(skip_of(self.verdict_of(key)?))
    }

    /// The verdicts over a Python graph alone, for a command that runs its nodes without a build plan.
    #[staticmethod]
    fn for_python(graph: &Bound<'_, PyAny>) -> PyResult<Self> {
        Self::python_only(graph)
    }

    /// Record a Python node's or an ingress load's result as it completes.
    fn record_result(&self, result: &Bound<'_, PyAny>) -> PyResult<()> {
        self.record_python(result)
    }

    /// Whether the Python node `name` runs: when it does not, records it as not run and says why, `hard` or `soft`, and which node's outcome held it back, by graph id such as `model:orders`.
    fn skip_node(
        &self,
        py: Python<'_>,
        name: &str,
    ) -> PyResult<Option<(String, &'static str, String)>> {
        Ok(self.decide_node(py, name)?.and_then(skip_of))
    }

    /// Why the Python check `name` does not run, `hard` or `soft` as `skip` words it, and whether a failure blocks it.
    fn skip_check(
        &self,
        py: Python<'_>,
        name: &str,
    ) -> PyResult<Option<(String, &'static str, bool)>> {
        let verdict: Option<Verdict> = self.decide_node(py, name)?;
        let failed: bool = matches!(
            verdict,
            Some(Verdict::Skip {
                cause: SkipCause::Failed,
                ..
            })
        );
        Ok(verdict
            .and_then(skip_of)
            .map(|(reason, mode, _)| (reason, mode, failed)))
    }

    /// Why the Python node `name`, which never became ready, did not run; records it as not run.
    fn not_run(&self, py: Python<'_>, name: &str) -> PyResult<(String, &'static str, String)> {
        if let Some(skip) = self.skip_node(py, name)? {
            return Ok(skip);
        }
        let mut waited: Option<String> = None;
        {
            let outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
            for id in ids_of(&self.python_ids, name) {
                waited = unended_upstream(&self.graph, &outcomes, &id, |_| true);
                if waited.is_some() {
                    break;
                }
            }
        }
        let Some(upstream) = waited else {
            return Err(PyRuntimeError::new_err(format!(
                "Python node {name} never became ready, yet every upstream of it ended"
            )));
        };
        for id in ids_of(&self.python_ids, name) {
            self.record_id(py, &id, Outcome::NotRun)?;
        }
        Ok((
            skip_reason(name_of(&upstream), SkipCause::NotRun),
            HARD_SKIP_MODE,
            upstream,
        ))
    }

    /// Whether the Python node `name` still waits on a SQL node this build runs that has not ended.
    fn waits(&self, name: &str) -> PyResult<bool> {
        let outcomes = self.outcomes.lock().map_err(|_| poisoned())?;
        Ok(ids_of(&self.python_ids, name).iter().any(|id| {
            unended_upstream(&self.graph, &outcomes, id, |up| self.planned.contains(up)).is_some()
        }))
    }

    /// The plan keys recorded as ended, which the build scheduler takes as done before it starts.
    fn ended<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.keys_where(py, |outcomes, index| outcomes.ended_at(index).is_some())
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

/// `parts` with the Python graph's nodes, their SQL and Python upstreams, and the loaders' gates.
fn python_parts(
    graph: &Bound<'_, PyAny>,
    loader_gates: &LoaderGates,
    mut python_ids: HashMap<String, Vec<String>>,
    mut parts: GraphParts,
) -> PyResult<(HashMap<String, Vec<String>>, GraphParts)> {
    let mut sql_reads: Vec<(String, String)> = Vec::new();
    for node in native_field(graph, "nodes")?.try_iter()? {
        let node: Bound<'_, PyAny> = node?;
        let name: String = native_field(&node, "name")?.extract()?;
        let kind: String = native_field(&node, "kind")?.str()?.extract()?;
        let ids: &mut Vec<String> = python_ids.entry(name.clone()).or_default();
        if ids.is_empty() {
            ids.push(format!("{kind}:{name}"));
        }
        parts.any_of.extend(ids.iter().cloned());
        for reference in native_field(&node, "sql_deps")?.try_iter()? {
            let reference: Bound<'_, PyAny> = reference?;
            let kind: String = native_field(&reference, "kind")?.str()?.extract()?;
            let read: String = format!("{kind}:{}", native_field(&reference, "name")?.str()?);
            sql_reads.push((read, name.clone()));
        }
    }
    for ids in python_ids.values() {
        parts.nodes.extend(ids.iter().cloned());
    }
    for (read, name) in sql_reads {
        for id in ids_of(&python_ids, &name) {
            parts.edges.push((read.clone(), id));
        }
    }
    let upstream_deps: Bound<'_, PyDict> = native_field(graph, "upstream_deps")?.cast_into()?;
    for (name, upstreams) in upstream_deps.iter() {
        let name: String = name.extract()?;
        for upstream in upstreams.try_iter()? {
            let upstream: String = upstream?.extract()?;
            for up in ids_of(&python_ids, &upstream) {
                for id in ids_of(&python_ids, &name) {
                    parts.edges.push((up.clone(), id));
                }
            }
        }
    }
    for (loader, gates) in loader_gates {
        for (gate, frontier) in gates {
            for gate_id in ids_of(&python_ids, gate) {
                for id in ids_of(&python_ids, loader) {
                    parts.gates.push((id, gate_id.clone(), *frontier));
                }
            }
        }
    }
    Ok((python_ids, parts))
}

/// A verdict as `skip` words it: `hard` when held back, `soft` when what the node last produced stands, with the graph id of the node whose outcome decided it.
fn skip_of(verdict: Verdict) -> Option<(String, &'static str, String)> {
    match verdict {
        Verdict::Run => None,
        Verdict::Skip { root, cause } => {
            Some((skip_reason(name_of(&root), cause), HARD_SKIP_MODE, root))
        }
        Verdict::Keep { root } => Some((
            skip_reason(name_of(&root), SkipCause::NotRun),
            SOFT_SKIP_MODE,
            root,
        )),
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
fn ids_of(python_ids: &HashMap<String, Vec<String>>, name: &str) -> Vec<String> {
    python_ids.get(name).cloned().unwrap_or_default()
}

fn poisoned() -> pyo3::PyErr {
    PyRuntimeError::new_err("build verdicts lock poisoned")
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<BuildVerdicts>()?;
    module.add_class::<NodeOutcome>()
}
