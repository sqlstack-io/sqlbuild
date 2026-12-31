//! Ingress Python before the build and read-side assets as nodes of the build's plan.

use sqlbuild_python_compile::compile_driver::main::setup::load_refusals::load_refusals;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use dagnet_server::runs::models::NodeLogLevel;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use pyo3::{pyclass, pymethods};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::python_plan::models::RoundTripLoader;
use sqlbuild_core::build_command::main::render_python_node_log_line::render_python_node_log_line;
use sqlbuild_core::build_command::main::render_python_node_rows::render_python_node_rows;
use sqlbuild_core::build_command::models::PythonNodeRow;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_host::entries::models::ExecutorHost;

use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::build_command::main::boolean::boolean;
use sqlbuild_python_base::build_command::main::emit::emit;
use sqlbuild_python_base::build_command::main::frozenset::frozenset;
use sqlbuild_python_base::build_command::main::none::none;
use sqlbuild_python_base::build_command::main::text::text;
use sqlbuild_python_base::build_command::main::tuple::tuple;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced_keywords::replaced_keywords;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_base::warehouse_access::models::KeptOutputs;
use sqlbuild_python_compile::compile_driver::main::setup::build_project_relation_targets::build_project_relation_targets;
use sqlbuild_python_compile::compile_driver::main::setup::build_python_relation_targets::build_python_relation_targets;
use sqlbuild_python_compile::compile_driver::main::setup::project_target_settings::project_target_settings;
use sqlbuild_python_compile::compile_driver::models::TargetSettingsValues;
use sqlbuild_python_front::compile_driver::main::planned_loader_projects::planned_loader_projects;
use sqlbuild_python_output::build_progress::main::rows_written_callback::rows_written_callback;
use sqlbuild_python_output::build_progress::models::BuildProgressCallbacks;
use sqlbuild_python_project::graph::main::python_nodes::build_python_sql_run_lifecycle::build_python_sql_run_lifecycle;
use sqlbuild_python_project::graph::main::python_nodes::load_python_deps::load_python_deps;
use sqlbuild_python_project::graph::main::python_nodes::native_run_lifecycle::native_run_lifecycle;
use sqlbuild_python_project::graph::main::python_nodes::python_node_graph::python_node_graph;
use sqlbuild_python_project::planner_scope::main::build_intermediate_source_map::build_intermediate_source_map;
use sqlbuild_python_project::project_snapshot::models::WorkerBuild;

use crate::bindings::_helpers::build_command::verdicts::{BuildVerdicts, LoaderGates, NodeOutcome};
use crate::bindings::_helpers::sql_test_command::timeouts::resolve_cancel_grace;

/// The cursor window and output settings the Python lifecycle runs with.
pub(crate) struct LifecycleInputs<'py> {
    pub(crate) cursors: [Bound<'py, PyAny>; 4],
    pub(crate) on_node_start: Bound<'py, PyAny>,
    pub(crate) on_node_complete: Bound<'py, PyAny>,
    /// The build's progress, which takes a running load's rows so far whichever stage runs it.
    pub(crate) progress: Bound<'py, BuildProgressCallbacks>,
    pub(crate) providers: Bound<'py, PyAny>,
}

fn node_rows(results: &Bound<'_, PyAny>) -> PyResult<Vec<PythonNodeRow>> {
    let mut rows: Vec<PythonNodeRow> = Vec::new();
    for result in results.try_iter()? {
        let result: Bound<'_, PyAny> = result?;
        rows.push(PythonNodeRow {
            kind: native_field(&result, "kind")?.extract()?,
            node_name: native_field(&result, "node_name")?.extract()?,
            status: native_field(&result, "status")?.str()?.extract()?,
            error_message: native_field(&result, "error_message")?.extract()?,
            skip_reason: native_field(&result, "skip_reason")?.extract()?,
        });
    }
    Ok(rows)
}

/// Write human-readable asset rows.
pub(crate) fn write_python_node_results(
    stream: &Bound<'_, PyAny>,
    results: &Bound<'_, PyAny>,
    use_color: bool,
) -> PyResult<()> {
    let rendered: String = render_python_node_rows(&node_rows(results)?, CliStyle { use_color });
    emit(stream, &rendered)
}

fn result_names(results: &Bound<'_, PyAny>) -> PyResult<HashSet<String>> {
    results
        .try_iter()?
        .map(|result| native_field(&result?, "node_name")?.extract())
        .collect()
}

fn names_set<'py>(py: Python<'py>, names: &[String]) -> PyResult<Bound<'py, PyAny>> {
    let values: Vec<Bound<'py, PyAny>> = names.iter().map(|name| text(py, name)).collect();
    frozenset(py, &values)
}

/// Reports one read-side Python node to progress, and so to a worker's server, and writes its row.
#[pyclass(module = "sqlbuild._native", frozen)]
pub(crate) struct PythonNodeReporter {
    on_node_complete: Py<PyAny>,
    verdicts: Py<BuildVerdicts>,
    stream: Py<PyAny>,
    use_color: bool,
    worker: Option<Arc<WorkerBuild>>,
}

#[pymethods]
impl PythonNodeReporter {
    /// A worker records an asset as running once it really starts.
    fn started(&self, py: Python<'_>, name: &str) -> PyResult<()> {
        self.worker
            .as_ref()
            .map_or(Ok(()), |worker| worker.start_asset(py, name))
    }

    /// A worker records an item that was running when the run was cancelled as cancelled, and with `external_work` why work it started may still be running.
    #[pyo3(signature = (name, external_work=None))]
    fn cancelled(&self, py: Python<'_>, name: &str, external_work: Option<&str>) -> PyResult<()> {
        self.worker
            .as_ref()
            .map_or(Ok(()), |worker| match external_work {
                Some(note) => worker.cancel_asset_unconfirmed(py, name, note),
                None => worker.cancel_asset(py, name),
            })
    }

    /// A worker records that the running steps `names` are running their cancel callbacks for up to `grace_seconds`.
    fn stopping(&self, py: Python<'_>, names: Vec<String>, grace_seconds: f64) -> PyResult<()> {
        let Some(worker) = &self.worker else {
            return Ok(());
        };
        let seconds: u32 = grace_seconds.ceil().clamp(0.0, f64::from(u32::MAX)) as u32;
        for name in names {
            worker.asset_stopping(py, &name, seconds)?;
        }
        Ok(())
    }

    /// The most grace a step gets once the worker lost its server; `None` otherwise, and outside a worker.
    fn grace_limit(&self, py: Python<'_>) -> PyResult<Option<f64>> {
        self.worker.as_ref().map_or(Ok(None), |worker| {
            worker.worker.bind(py).get().lost_control_grace(py)
        })
    }

    /// A line the running asset `name` logged with `ctx.log`: printed now, and queued for a worker's server.
    fn logged(&self, py: Python<'_>, name: &str, level: &str, message: &str) -> PyResult<()> {
        if let Some(worker) = &self.worker {
            let level: NodeLogLevel = match level {
                "warning" => NodeLogLevel::Warning,
                "error" => NodeLogLevel::Error,
                _ => NodeLogLevel::Info,
            };
            worker.asset_log(name, (level, message));
        }
        emit(
            self.stream.bind(py),
            &render_python_node_log_line(
                ("asset", name),
                (level, message),
                CliStyle {
                    use_color: self.use_color,
                },
            ),
        )
    }

    fn __call__(&self, py: Python<'_>, result: Bound<'_, PyAny>) -> PyResult<()> {
        self.verdicts.get().record_python(&result)?;
        self.on_node_complete.bind(py).call1((&result,))?;
        write_python_node_results(self.stream.bind(py), &tuple(py, &[result])?, self.use_color)
    }
}

/// Mutable state of direct-mode Python lifecycle execution.
#[pyclass(module = "sqlbuild._native", frozen)]
pub(crate) struct DirectPythonLifecycle {
    plan: Py<PyAny>,
    discovered: Py<PyAny>,
    reporter: Py<PythonNodeReporter>,
    /// Runs the read-side Python nodes the build scheduler dispatches, `None` when the build has none.
    read_side_tracker: Option<Py<PyAny>>,
    ingress_python_results: Py<PyAny>,
    ingress_load_results: Py<PyAny>,
    ingress_loader_names: Py<PyAny>,
    /// Whether each node runs, given what its upstream nodes did, Python and SQL alike.
    verdicts: Py<BuildVerdicts>,
}

#[pymethods]
impl DirectPythonLifecycle {
    /// Report a finished SQL node.
    fn on_node_complete(&self, py: Python<'_>, node_result: Bound<'_, PyAny>) -> PyResult<()> {
        self.reporter
            .get()
            .on_node_complete
            .bind(py)
            .call1((&node_result,))
            .map(drop)
    }
}

impl DirectPythonLifecycle {
    /// Ingress results, then read-side results.
    pub(crate) fn python_results<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let mut results: Vec<Bound<'py, PyAny>> = self
            .ingress_python_results
            .bind(py)
            .try_iter()?
            .collect::<PyResult<_>>()?;
        if let Some(tracker) = &self.read_side_tracker {
            for result in native_field(tracker.bind(py), "results")?.try_iter()? {
                results.push(result?);
            }
        }
        tuple(py, &results)
    }

    /// SQL-stage loaders, keeping dependencies Python ingress already satisfied only when needed.
    pub(crate) fn loader_functions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let loaders: Vec<Bound<'py, PyAny>> =
            native_field(self.discovered.bind(py), "loader_functions")?
                .try_iter()?
                .collect::<PyResult<_>>()?;
        let functions: Vec<Bound<'py, PyAny>> = loaders
            .iter()
            .map(|loader| native_field(loader, "function"))
            .collect::<PyResult<_>>()?;
        let functions: Bound<'py, PyAny> = frozenset(py, &functions)?;
        let ingress: &Bound<'py, PyAny> = self.ingress_loader_names.bind(py);
        let mut handoff: Vec<Bound<'py, PyAny>> = Vec::new();
        for loader in loaders {
            let keeps_all: bool = !ingress.contains(native_field(&loader, "name")?)?;
            let mut dependencies: Vec<Bound<'py, PyAny>> = Vec::new();
            for dependency in native_field(&loader, "depends_on")?.try_iter()? {
                let dependency: Bound<'py, PyAny> = dependency?;
                if keeps_all || functions.contains(&dependency)? {
                    dependencies.push(dependency);
                }
            }
            let changes: Bound<'py, PyDict> = PyDict::new(py);
            changes.set_item("depends_on", tuple(py, &dependencies)?)?;
            handoff.push(replaced_keywords(&loader, &changes)?);
        }
        tuple(py, &handoff)
    }

    /// Record the SQL nodes `done` as already ended.
    pub(crate) fn record_done<'py>(
        &self,
        py: Python<'py>,
        done: &[(Bound<'py, PyAny>, NodeOutcome)],
    ) -> PyResult<()> {
        let verdicts: Bound<'py, BuildVerdicts> = self.verdicts(py);
        for (key, outcome) in done {
            verdicts.get().record_key(key, *outcome)?;
        }
        Ok(())
    }

    /// What runs the plan's Python nodes, `None` when it has none.
    pub(crate) fn python_nodes<'py>(&self, py: Python<'py>) -> Bound<'py, PyAny> {
        self.read_side_tracker
            .as_ref()
            .map_or_else(|| none(py), |tracker| tracker.bind(py).clone())
    }

    pub(crate) fn ingress_load_results<'py>(&self, py: Python<'py>) -> Bound<'py, PyAny> {
        self.ingress_load_results.bind(py).clone()
    }

    /// Whether read-side Python assets run during the build; the build scheduler does not see what they read.
    pub(crate) fn has_read_side(&self) -> bool {
        self.read_side_tracker.is_some()
    }

    /// The plan the build runs, with each read-side Python asset a node of it.
    pub(crate) fn plan<'py>(&self, py: Python<'py>) -> Bound<'py, PyAny> {
        self.plan.bind(py).clone()
    }

    /// Whether each node runs, given what its upstream nodes did.
    pub(crate) fn verdicts<'py>(&self, py: Python<'py>) -> Bound<'py, BuildVerdicts> {
        self.verdicts.bind(py).clone()
    }

    /// Report Python nodes that never ran.
    pub(crate) fn finalize(&self, py: Python<'_>) -> PyResult<()> {
        let Some(tracker) = &self.read_side_tracker else {
            return Ok(());
        };
        let finalized: Bound<'_, PyAny> = tracker
            .bind(py)
            .call_method0("finalize_unrun_python_nodes")?;
        for result in finalized.try_iter()? {
            self.reporter.get().__call__(py, result?)?;
        }
        Ok(())
    }
}

struct RuntimeParts<'a, 'py> {
    adapter: &'a Bound<'py, PyAny>,
    /// The build's connection config, and the target's `loader_connection` config or `None`.
    connection_configs: (&'a Bound<'py, PyAny>, Bound<'py, PyAny>),
    project: &'a Bound<'py, PyAny>,
    reload: bool,
    /// Whether `--allow-type-change-rebuild` lets a loader rebuild its table for a type change.
    rebuild_allowed: bool,
    defaults: (Bound<'py, PyAny>, Bound<'py, PyAny>),
    target_config: TargetSettingsValues,
    relations: (Bound<'py, PyAny>, Bound<'py, PyAny>),
    inputs: &'a LifecycleInputs<'py>,
    /// Each Python node's job warehouse, by name.
    warehouses: BTreeMap<String, String>,
    /// Each Python node's job `[retry]` by `kind:name`, for a local build; a server worker's run is retried by the server.
    job_retries: BTreeMap<String, (u8, u32)>,
    /// The first server run of a worker's rerun chain; `None` outside a worker.
    root_run_id: Option<String>,
    /// The most nodes the build runs at once, which ingress loaders run within.
    concurrency: i64,
    /// The run's default `cancel_grace` in seconds, when the project or target sets one.
    cancel_grace: Option<u64>,
}

fn node_runtime<'py>(
    parts: &RuntimeParts<'_, 'py>,
    (connection, reports): (&Bound<'py, PyAny>, &StepReports<'py>),
    (loader_projects, load_refusals): (&Bound<'py, PyDict>, &Bound<'py, PyDict>),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = connection.py();
    let [start_ts, end_ts, start_int, end_int] = &parts.inputs.cursors;
    let (on_log, on_stopping, grace_limit) = reports;
    let mut grace: Vec<(&str, Bound<'py, PyAny>)> = vec![
        ("on_stopping", on_stopping.clone()),
        ("cancel_grace_limit", grace_limit.clone()),
    ];
    if let Some(seconds) = parts.cancel_grace {
        grace.push((
            "cancel_grace_seconds",
            pyo3::IntoPyObjectExt::into_bound_py_any(seconds as f64, py)?,
        ));
    }
    call_with(
        &host_entry(py, ExecutorHost::PythonNodeRuntime)?,
        &[
            ("adapter", parts.adapter.clone()),
            ("connection_config", parts.connection_configs.0.clone()),
            (
                "loader_connection_config",
                parts.connection_configs.1.clone(),
            ),
            ("connection", connection.clone()),
            ("run_id", native_field(parts.project, "run_id")?),
            (
                "target",
                native_field(parts.project, "effective_target_name")?,
            ),
            ("vars", native_field(parts.project, "effective_vars")?),
            ("is_reload", boolean(py, parts.reload)),
            (
                "allow_type_change_rebuild",
                boolean(py, parts.rebuild_allowed),
            ),
            ("target_config", parts.target_config.record(py)?),
            ("default_database", parts.defaults.0.clone()),
            ("default_schema", parts.defaults.1.clone()),
            (
                "loader_location",
                pyo3::IntoPyObjectExt::into_bound_py_any(
                    parts.target_config.loader_locations(parts.adapter)?,
                    py,
                )?,
            ),
            ("start_cursor_ts", start_ts.clone()),
            ("end_cursor_ts", end_ts.clone()),
            ("start_cursor_int", start_int.clone()),
            ("end_cursor_int", end_int.clone()),
            ("relation_targets", parts.relations.0.clone()),
            ("project_relations", parts.relations.1.clone()),
            ("providers", parts.inputs.providers.clone()),
            (
                "node_warehouses",
                pyo3::IntoPyObject::into_pyobject(parts.warehouses.clone(), py)?.into_any(),
            ),
            (
                "job_retries",
                pyo3::IntoPyObject::into_pyobject(parts.job_retries.clone(), py)?.into_any(),
            ),
            (
                "chain_run_id",
                pyo3::IntoPyObject::into_pyobject(parts.root_run_id.clone(), py)?.into_any(),
            ),
            ("loader_projects", loader_projects.clone().into_any()),
            (
                "max_concurrency",
                pyo3::IntoPyObject::into_pyobject(parts.concurrency, py)?.into_any(),
            ),
            ("on_log", on_log.clone()),
            ("load_refusals", load_refusals.clone().into_any()),
        ]
        .into_iter()
        .chain(grace)
        .collect::<Vec<_>>(),
    )
}

/// The reporter's `logged`, `stopping` and `grace_limit`, which every Python step's runtime takes.
type StepReports<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>);

/// Lifecycle plan, graph and source map shared by ingress and read-side execution.
struct LifecyclePlan<'py> {
    graph: Bound<'py, PyAny>,
    plan: Bound<'py, PyAny>,
    source_map: Bound<'py, PyAny>,
    round_trips: Vec<RoundTripLoader>,
}

fn lifecycle_plan<'py>(
    discovered: &Bound<'py, PyAny>,
    pipeline: &Bound<'py, PyAny>,
) -> PyResult<LifecyclePlan<'py>> {
    let py: Python<'py> = discovered.py();
    let plan_output: Bound<'py, PyAny> = native_field(pipeline, "plan_output")?;
    let graph: Bound<'py, PyAny> = python_node_graph(discovered)?;
    let selection: Bound<'py, PyAny> = new_record_with(
        py,
        RecordId::PythonSqlRunSelection,
        &[
            (
                "sql_keys",
                imported(py, "builtins", "frozenset")?
                    .call1((native_field(&plan_output, "upstream_deps")?,))?,
            ),
            (
                "python_node_names",
                native_field(pipeline, "python_node_names")?,
            ),
        ],
    )?;
    let load_deps: BTreeSet<String> = load_python_deps(&plan_output)?;
    let plan: Bound<'py, PyAny> =
        build_python_sql_run_lifecycle(&selection, &graph.clone(), load_deps.clone())?;
    let round_trips: Vec<RoundTripLoader> =
        native_run_lifecycle(&selection, (&graph, &load_deps))?.round_trip_loaders;
    let source_type: Bound<'py, PyAny> = enum_member(py, RecordId::CompiledResourceType, "SOURCE")?;
    let mut keys: Vec<Bound<'py, PyAny>> = Vec::new();
    for name in native_field(&plan, "ingress_loader_names")?.try_iter()? {
        keys.push(new_record_with(
            py,
            RecordId::CompiledObjectKey,
            &[("name", name?), ("resource_type", source_type.clone())],
        )?);
    }
    let source_map: Bound<'py, PyAny> =
        imported(py, "builtins", "dict")?.call1((native_field(&plan_output, "source_map")?,))?;
    source_map.call_method1(
        "update",
        (build_intermediate_source_map(
            &native_field(pipeline, "project")?,
            &frozenset(py, &keys)?,
        )
        .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?,),
    )?;
    Ok(LifecyclePlan {
        graph,
        plan,
        source_map,
        round_trips,
    })
}

fn asset_names(
    discovered: &Bound<'_, PyAny>,
    pipeline: &Bound<'_, PyAny>,
) -> PyResult<Vec<String>> {
    let mut known: HashSet<String> = HashSet::new();
    for node in native_field(discovered, "asset_functions")?.try_iter()? {
        known.insert(native_field(&node?, "name")?.extract()?);
    }
    let mut names: Vec<String> = Vec::new();
    for name in native_field(pipeline, "python_node_names")?.try_iter()? {
        let name: String = name?.extract()?;
        if known.contains(&name) {
            names.push(name);
        }
    }
    Ok(names)
}

/// Execute ingress Python and prepare read-side dispatch for a direct build.
pub(crate) fn prepare_direct_python_lifecycle<'py>(
    context: &crate::bindings::_helpers::build_command::invocation::BuildContext<'py>,
    pipeline: &Bound<'py, PyAny>,
    inputs: &LifecycleInputs<'py>,
) -> PyResult<Bound<'py, DirectPythonLifecycle>> {
    let py: Python<'py> = context.py();
    let discovered: Bound<'py, PyAny> = context.get("discovered_inputs")?;
    let adapter: Bound<'py, PyAny> = context.get("adapter")?;
    let connection_config: Bound<'py, PyAny> = context.get("connection_config")?;
    let project: Bound<'py, PyAny> = native_field(pipeline, "project")?;
    let plan_output: Bound<'py, PyAny> = native_field(pipeline, "plan_output")?;
    let include_python: bool = context.request_flag("include_python")?;
    let selected: Vec<String> = if include_python {
        asset_names(&discovered, pipeline)?
    } else {
        Vec::new()
    };
    let lifecycle: LifecyclePlan<'py> = lifecycle_plan(&discovered, pipeline)?;
    let mut loader_gates: LoaderGates = round_trip_gates(&lifecycle);
    if !include_python {
        drop_read_side_frontiers(
            &mut loader_gates,
            &native_field(&lifecycle.plan, "ingress_python_node_names")?,
        )?;
    }
    let worker: Option<&WorkerBuild> = context.worker.as_deref();
    let upstream = worker.map_or(&[][..], WorkerBuild::upstream_outcomes);
    let target: Option<String> = context.get("effective_target_name")?.extract()?;
    let python = Some((&lifecycle.graph, &loader_gates, target.as_deref()));
    let mut built: BuildVerdicts = BuildVerdicts::build(&plan_output, python, upstream)?;
    built.kept = KeptOutputs::new(&plan_output, (&adapter, &connection_config))?;
    let verdicts: Bound<'py, BuildVerdicts> = Bound::new(py, built)?;
    let ingress_names: Bound<'py, PyAny> =
        native_field(&lifecycle.plan, "ingress_python_node_names")?;
    if let Some(worker) = worker {
        let read_side = native_field(&lifecycle.plan, "read_side_python_node_names")?;
        let runs = ingress_names.try_iter()?.chain(read_side.try_iter()?);
        let names = runs.map(|name| name?.extract::<String>());
        let held = verdicts.get().seed((upstream, worker.selection()), names)?;
        worker.nodes_held_back(py, held)?;
    }
    let required: Bound<'py, PyAny> = call_with(
        &native_field(&lifecycle.graph, "selected_sql_refs")?,
        &[(
            "selected_names",
            ingress_names.call_method1(
                "__or__",
                (native_field(
                    &lifecycle.plan,
                    "read_side_python_node_names",
                )?,),
            )?,
        )],
    )?;
    let relation_targets: Bound<'py, PyAny> =
        build_python_relation_targets(&adapter, &project, &plan_output, &required)
            .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    let project_relations: Bound<'py, PyAny> =
        build_project_relation_targets(&adapter, &plan_output)
            .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    let target_config: TargetSettingsValues =
        project_target_settings(&discovered, &project, (&connection_config, &adapter))?;
    let defaults = target_config.node_locations(&adapter)?;
    let loader_projects = planned_loader_projects(
        &discovered,
        &project,
        (
            native_field(&project, "effective_target_name")?
                .extract::<Option<String>>()?
                .as_deref(),
            target_config
                .loader_locations(&adapter)?
                .1
                .extract::<Option<String>>()?
                .as_deref(),
        ),
        (
            &connection_config,
            &context.get("loader_connection_config")?,
        ),
    )?;
    let refusals: Bound<'py, PyDict> = load_refusals(&plan_output)?;
    let parts: RuntimeParts<'_, 'py> = RuntimeParts {
        adapter: &adapter,
        connection_configs: (&connection_config, context.get("loader_connection_config")?),
        project: &project,
        reload: context.request_flag("reload_sources")?,
        rebuild_allowed: context.request_flag("allow_type_change_rebuild")?,
        defaults,
        target_config,
        relations: (relation_targets, project_relations),
        inputs,
        warehouses: native_field(pipeline, "python_node_warehouses")?.extract()?,
        job_retries: if context.worker.is_none() {
            native_field(pipeline, "python_node_retries")?.extract()?
        } else {
            BTreeMap::new()
        },
        root_run_id: context
            .worker
            .as_ref()
            .map(|worker| worker.root_run_id().to_string()),
        concurrency: context.concurrency()?.limit,
        cancel_grace: resolve_cancel_grace((&project, &discovered))?,
    };
    let reporter: Bound<'py, PythonNodeReporter> = Bound::new(
        py,
        PythonNodeReporter {
            on_node_complete: inputs.on_node_complete.clone().unbind(),
            verdicts: verdicts.clone().unbind(),
            stream: context.stream.clone().unbind(),
            use_color: context.use_color,
            worker: context.worker.clone(),
        },
    )?;
    let report = |method: &str| reporter.getattr(method);
    let (on_asset_start, on_node_cancelled) = (report("started")?, report("cancelled")?);
    let reports: StepReports<'py> = (
        report("logged")?,
        report("stopping")?,
        report("grace_limit")?,
    );
    let mut ingress_python: Bound<'py, PyAny> = tuple(py, &[])?;
    let mut ingress_loads: Bound<'py, PyAny> = tuple(py, &[])?;
    if ingress_names.is_truthy()? {
        if let Some(worker) = &context.worker {
            worker.wait_for_writes(py, &worker.write_set_sources())?;
        }
        let sql_stage_sources: Vec<Bound<'py, PyAny>> =
            native_field(&plan_output, "source_load_entries")?
                .try_iter()?
                .map(|entry| native_field(&native_field(&entry?, "key")?, "name"))
                .collect::<PyResult<_>>()?;
        let connection: Bound<'py, PyAny> =
            adapter.call_method1("connect", (connection_config.clone(),))?;
        let executed: PyResult<Bound<'py, PyAny>> = (|| {
            let callbacks: Bound<'py, PyAny> = call_with(
                &host_entry(py, ExecutorHost::IngressCallbacks)?,
                &[
                    ("use_color", boolean(py, context.use_color)),
                    ("on_node_start", inputs.on_node_start.clone()),
                    ("on_node_complete", inputs.on_node_complete.clone()),
                    ("on_asset_start", on_asset_start.clone()),
                    ("on_node_cancelled", on_node_cancelled.clone()),
                    (
                        "on_rows_written",
                        rows_written_callback(inputs.progress.as_any())?,
                    ),
                ],
            )?;
            call_with(
                &host_entry(py, ExecutorHost::RunIngressPythonLoaderNodes)?,
                &[
                    ("python_graph", lifecycle.graph.clone()),
                    ("selected_python_names", ingress_names.clone()),
                    (
                        "loader_functions",
                        native_field(&discovered, "loader_functions")?,
                    ),
                    ("source_map", lifecycle.source_map.clone()),
                    ("sql_stage_sources", tuple(py, &sql_stage_sources)?),
                    (
                        "runtime",
                        node_runtime(
                            &parts,
                            (&connection, &reports),
                            (&loader_projects, &refusals),
                        )?,
                    ),
                    ("verdicts", verdicts.clone().into_any()),
                    ("callbacks", callbacks),
                ],
            )
        })();
        let closed: PyResult<Bound<'py, PyAny>> = adapter.call_method1("close", (connection,));
        let executed: Bound<'py, PyAny> = executed?;
        closed?;
        ingress_python = native_field(&executed, "python_results")?;
        ingress_loads = native_field(&executed, "load_results")?;
        for result in ingress_python.try_iter()?.chain(ingress_loads.try_iter()?) {
            verdicts.get().record_python(&result?)?;
        }
        write_python_node_results(&context.stream, &ingress_python, context.use_color)?;
    }
    let ingress_set: HashSet<String> = ingress_names
        .try_iter()?
        .map(|name| name?.extract())
        .collect::<PyResult<_>>()?;
    let ran: HashSet<String> = result_names(&ingress_python)?;
    let read_side: Vec<String> = selected
        .into_iter()
        .filter(|name| !ingress_set.contains(name) && !ran.contains(name))
        .collect();
    let mut read_side_tracker: Option<Py<PyAny>> = None;
    if !read_side.is_empty() {
        let tracker: Bound<'py, PyAny> = call_with(
            &host_entry(py, ExecutorHost::CreateReadSidePythonExecutionTracker)?,
            &[
                ("python_graph", lifecycle.graph.clone()),
                ("selected_python_names", names_set(py, &read_side)?),
                (
                    "runtime",
                    node_runtime(&parts, (&none(py), &reports), (&loader_projects, &refusals))?,
                ),
                ("verdicts", verdicts.clone().into_any()),
                ("on_node_complete", reporter.clone().into_any()),
                ("on_asset_start", on_asset_start.clone()),
                ("on_node_cancelled", on_node_cancelled.clone()),
            ],
        )?;
        read_side_tracker = Some(tracker.unbind());
    }
    let prepared = Bound::new(
        py,
        DirectPythonLifecycle {
            plan: scheduler_plan(&plan_output, &lifecycle, &read_side)?.unbind(),
            discovered: discovered.unbind(),
            reporter: reporter.unbind(),
            read_side_tracker,
            ingress_python_results: ingress_python.unbind(),
            ingress_load_results: ingress_loads.unbind(),
            ingress_loader_names: native_field(&lifecycle.plan, "ingress_loader_names")?.unbind(),
            verdicts: verdicts.unbind(),
        },
    )?;
    Ok(prepared)
}

/// `plan` with each read-side Python asset as a node of it, after the SQL it reads, planned or left out so it waits through it, and its read-side upstream, and before the source loads it gates.
fn scheduler_plan<'py>(
    plan: &Bound<'py, PyAny>,
    lifecycle: &LifecyclePlan<'py>,
    read_side: &[String],
) -> PyResult<Bound<'py, PyAny>> {
    if read_side.is_empty() {
        return Ok(plan.clone());
    }
    let py: Python<'py> = plan.py();
    let python_type: Bound<'py, PyAny> = enum_member(py, RecordId::CompiledResourceType, "PYTHON")?;
    let mut python_keys: HashMap<&str, Bound<'py, PyAny>> = HashMap::new();
    for name in read_side {
        let key: Bound<'py, PyAny> = new_record_with(
            py,
            RecordId::CompiledObjectKey,
            &[
                ("name", text(py, name)),
                ("resource_type", python_type.clone()),
            ],
        )?;
        python_keys.insert(name, key);
    }
    let mut order: Vec<Bound<'py, PyAny>> = Vec::new();
    let mut planned: HashMap<ObjectKey, Bound<'py, PyAny>> = HashMap::new();
    for key in native_field(plan, "execution_order")?.try_iter()? {
        let key: Bound<'py, PyAny> = key?;
        planned.insert(object_key(&key, "resource_type")?, key.clone());
        order.push(key);
    }
    let mut graph: HashMap<ObjectKey, Bound<'py, PyAny>> = planned.clone();
    for key in native_field(plan, "upstream_deps")?
        .cast_into::<PyDict>()?
        .keys()
    {
        graph.insert(object_key(&key, "resource_type")?, key);
    }
    let mut edges: Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)> = Vec::new();
    let nodes: Bound<'py, PyDict> = native_field(&lifecycle.graph, "nodes_by_name")?.cast_into()?;
    let upstream_nodes: Bound<'py, PyDict> =
        native_field(&lifecycle.graph, "upstream_deps")?.cast_into()?;
    for name in read_side {
        let key: &Bound<'py, PyAny> = &python_keys[name.as_str()];
        if let Some(node) = nodes.get_item(name)? {
            for reference in native_field(&node, "sql_deps")?.try_iter()? {
                if let Some(read) = graph.get(&object_key(&reference?, "kind")?) {
                    edges.push((read.clone(), key.clone()));
                }
            }
        }
        if let Some(upstreams) = upstream_nodes.get_item(name)? {
            for upstream in upstreams.try_iter()? {
                if let Some(upstream) = python_keys.get(upstream?.extract::<String>()?.as_str()) {
                    edges.push((upstream.clone(), key.clone()));
                }
            }
        }
    }
    let mut producers: HashMap<String, Vec<Bound<'py, PyAny>>> = python_keys
        .iter()
        .map(|(name, key)| ((*name).to_owned(), vec![key.clone()]))
        .collect();
    for entry in native_field(plan, "source_load_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let loader: String = native_field(&entry, "loader")?.extract()?;
        let Some(round_trip) = lifecycle
            .round_trips
            .iter()
            .find(|trip| trip.name == loader)
        else {
            continue;
        };
        let Some(load) = planned.get(&object_key(&native_field(&entry, "key")?, "resource_type")?)
        else {
            continue;
        };
        for gate in &round_trip.gates {
            if let Some(gate) = python_keys.get(gate.as_str()) {
                edges.push((gate.clone(), load.clone()));
            }
        }
        producers.entry(loader).or_default().push(load.clone());
    }
    edges.extend(load_producer_edges(plan, &producers, &planned)?);
    let upstream: Bound<'py, PyDict> = native_field(plan, "upstream_deps")?
        .cast_into::<PyDict>()?
        .copy()?;
    let downstream: Bound<'py, PyDict> = native_field(plan, "downstream_deps")?
        .cast_into::<PyDict>()?
        .copy()?;
    for (from, to) in &edges {
        add_dependency(&upstream, to, from)?;
        add_dependency(&downstream, from, to)?;
    }
    let mut names: Vec<&String> = read_side.iter().collect();
    names.sort();
    order.extend(
        names
            .into_iter()
            .map(|name| python_keys[name.as_str()].clone()),
    );
    let changes: Bound<'py, PyDict> = PyDict::new(py);
    changes.set_item("execution_order", tuple(py, &order)?)?;
    changes.set_item("upstream_deps", upstream)?;
    changes.set_item("downstream_deps", downstream)?;
    replaced_keywords(plan, &changes)
}

/// An edge from each of a `load:`'s `producers` to the load, so it lists its files once they have run: a read-side Python node it depends on, or each source load of a round-trip loader it depends on.
fn load_producer_edges<'py>(
    plan: &Bound<'py, PyAny>,
    producers: &HashMap<String, Vec<Bound<'py, PyAny>>>,
    planned: &HashMap<ObjectKey, Bound<'py, PyAny>>,
) -> PyResult<Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> {
    let mut edges: Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)> = Vec::new();
    for entry in native_field(plan, "load_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let Some(load) = planned.get(&object_key(&native_field(&entry, "key")?, "resource_type")?)
        else {
            continue;
        };
        for dependency in native_field(&entry, "python_deps")?.extract::<Vec<String>>()? {
            let from = producers.get(&dependency).into_iter().flatten();
            edges.extend(from.map(|producer| (producer.clone(), load.clone())));
        }
    }
    Ok(edges)
}

/// The `(kind, name)` of a plan key or SQL reference, its kind read from the field `kind_field`.
fn object_key(key: &Bound<'_, PyAny>, kind_field: &str) -> PyResult<ObjectKey> {
    Ok((
        native_field(key, kind_field)?.str()?.extract()?,
        native_field(key, "name")?.str()?.extract()?,
    ))
}

/// Add `dependency` to `key`'s entry in `dependencies`, once.
fn add_dependency<'py>(
    dependencies: &Bound<'py, PyDict>,
    key: &Bound<'py, PyAny>,
    dependency: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let mut listed: Vec<Bound<'py, PyAny>> = match dependencies.get_item(key)? {
        Some(existing) => existing.try_iter()?.collect::<PyResult<_>>()?,
        None => Vec::new(),
    };
    for existing in &listed {
        if existing.eq(dependency)? {
            return Ok(());
        }
    }
    listed.push(dependency.clone());
    dependencies.set_item(key, tuple(key.py(), &listed)?)
}

/// Each round-trip loader's gating upstreams, each marked when it is on the frontier.
fn round_trip_gates(lifecycle: &LifecyclePlan<'_>) -> LoaderGates {
    let mut gates: LoaderGates = HashMap::new();
    for loader in &lifecycle.round_trips {
        let marked: Vec<(String, bool)> = loader
            .gates
            .iter()
            .map(|name| (name.clone(), loader.frontier.contains(name)))
            .collect();
        gates.insert(loader.name.clone(), marked);
    }
    gates
}

/// Without Python a read-side gate never runs, so no other gate's success may run its loader's load.
fn drop_read_side_frontiers(gates: &mut LoaderGates, ingress: &Bound<'_, PyAny>) -> PyResult<()> {
    for loader_gates in gates.values_mut() {
        let mut read_side: bool = false;
        for (gate, _) in loader_gates.iter() {
            read_side |= !ingress.contains(gate)?;
        }
        if read_side {
            for (_, frontier) in loader_gates.iter_mut() {
                *frontier = false;
            }
        }
    }
    Ok(())
}
