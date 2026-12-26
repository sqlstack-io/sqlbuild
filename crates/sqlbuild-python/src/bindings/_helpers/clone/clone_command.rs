//! `sqb clone`: copy or clone selected relations from an origin target into a destination target.

use sqlbuild_python_base::records::main::construct::new_error::new_error;
use std::sync::Arc;
use std::time::Instant;

use sqlbuild_python_project::project_snapshot::models::WorkerBuild;

use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyModule, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyBool, PyDict, PyDictMethods, PyString};
use pyo3::wrap_pyfunction;
use sqlbuild_core::cli_text::main::format_phase_line::format_phase_line;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_core::clone_text::errors::CloneTargetError;
use sqlbuild_core::clone_text::main::clone_exit_code::clone_exit_code;
use sqlbuild_core::clone_text::main::render_clone_completion::render_clone_completion;
use sqlbuild_core::clone_text::main::render_clone_header::render_clone_header;
use sqlbuild_core::clone_text::main::validate_clone_policy::validate_clone_policy;
use sqlbuild_core::clone_text::main::validate_clone_target_names::validate_clone_target_names;
use sqlbuild_core::clone_text::models::CloneItemText;
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_front::contracts::models::ConnectionRole;

use crate::bindings::_helpers::clone::clone_execution::{
    clone_plan_nodes, destination_entry_count, execute_clone_plan, resource_types_by_name,
};
use crate::bindings::_helpers::clone::clone_pipeline::{ClonePipeline, timed_clone_pipeline};
use crate::bindings::_helpers::clone::clone_progress::{clone_item_text, write_line};
use crate::bindings::_helpers::command_runtime::connection::project_connection_config;
use crate::bindings::_helpers::dbt_interop::reference_resolver::resolve_external_sql_reference_resolver;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::command_runtime::main::resolve_cli_adapter::resolve_cli_adapter;
use sqlbuild_python_base::invocation_phases::constants::{CONNECTED_PHASE, PLANNED_PHASE};
use sqlbuild_python_base::invocation_phases::main::phase_since::phase_since;
use sqlbuild_python_base::invocation_phases::main::start_phase::start_phase;
use sqlbuild_python_base::invocation_phases::models::InvocationPhase;
use sqlbuild_python_base::native_host::main::connection_failure::connection_failure;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::main::publish_invocation_phase::publish_invocation_phase;
use sqlbuild_python_base::presentation_text::main::stdout_supports_color::stdout_supports_color;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_driver::main::stages::discover_project_inputs::discover_project_inputs;
use sqlbuild_python_compile::compile_driver::models::DiscoveryRequest;
use sqlbuild_python_front::contracts::main::configured_target_names::configured_target_names;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_front::contracts::main::resolve_target_config::resolve_target_config;
use sqlbuild_python_front::contracts::main::resolve_target_name::resolve_target_name;
use sqlbuild_python_output::build_progress::models::PlanningProgressReporter;
use sqlbuild_python_output::result_output::main::results::format_clone_execution_json::format_clone_execution_json;
use sqlbuild_python_output::result_output::main::results::write_execution_json_output::write_execution_json_output;
use sqlbuild_python_planner::planner_entries::constants::PLANNING_PHASE;
use sqlbuild_python_planner::planner_entries::types::PhaseTimings;
use sqlbuild_python_planner::planner_phases::constants::{CONNECTING, DISCOVERING};
use sqlbuild_python_planner::planner_phases::main::timing::checked_step::checked_step;
use sqlbuild_python_planner::planner_warehouse::constants::CLONE_PREVIEW_UNKNOWNS;
use sqlbuild_python_planner::planner_warehouse::models::{PlannerReads, SyncedReads};
use sqlbuild_state::warehouse_state::models::WarehouseState;
use sqlbuild_python_project::planner_selection::main::reject_unit_test_selectors::reject_unit_test_selectors;

const CLONE_LOGGER: &str = "sqlbuild.clone";
/// The clone phase that copies relations into the destination.
const EXECUTION_PHASE: &str = "execution";
const NO_DESTINATION: (&str, &str) = (
    "C406",
    "clone requires --to when the project has no active target",
);
const NOTHING_TO_CLONE: (&str, &str) =
    ("C407", "no cloneable resources found in the selected scope");

/// The discovered project, adapter and output context of one clone.
pub(crate) struct Invocation<'py> {
    pub(crate) project_dir: Bound<'py, PyAny>,
    pub(crate) discovered: Bound<'py, PyAny>,
    pub(crate) adapter_name: String,
    pub(crate) adapter: Bound<'py, PyAny>,
    pub(crate) destination: String,
    pub(crate) style: CliStyle,
    /// The stdout of the invocation, which progress keeps writing to while output is captured.
    pub(crate) stream: Bound<'py, PyAny>,
    /// A server run's worker, which records each cloned item as a run node.
    pub(crate) worker: Option<Arc<WorkerBuild>>,
}

fn user_error(py: Python<'_>, (code, message): (&str, &str)) -> PyErr {
    new_error(py, ErrorId::CliUser, message, (Some(code), None))
}

fn target_error(py: Python<'_>, error: CloneTargetError) -> PyErr {
    user_error(py, (error.code, &error.message))
}

fn text<'py>(py: Python<'py>, value: &str) -> Bound<'py, PyAny> {
    PyString::new(py, value).into_any()
}

fn progress_reporter<'py>(
    stream: &Bound<'py, PyAny>,
    style: CliStyle,
) -> PyResult<Bound<'py, PlanningProgressReporter>> {
    let py: Python<'py> = stream.py();
    Bound::new(
        py,
        PlanningProgressReporter::new(py, stream, style.use_color)?,
    )
}

fn lifecycle<'py>(py: Python<'py>, (kind, name): (&str, &str)) -> PyResult<Bound<'py, PyAny>> {
    call_with(
        &host_entry(py, ExecutorHost::OperationLifecycle)?,
        &[
            ("operation_kind", text(py, kind)),
            ("operation_name", text(py, name)),
        ],
    )
}

fn clone_policy(discovered: &Bound<'_, PyAny>, (target, flag): (&str, &str)) -> PyResult<bool> {
    let py: Python<'_> = discovered.py();
    let config = resolve_target_config(
        py,
        &native_field(discovered, "project_config")?,
        &native_field(discovered, "local_config")?,
        &text(py, target),
    )?;
    native_field(&native_field(&config, "clone")?, flag)?.is_truthy()
}

/// Discover the project, resolve and validate the targets, and resolve the adapter; progress goes to `sys.<stream>`.
fn invocation<'py>(
    py: Python<'py>,
    request: &Bound<'py, PyAny>,
    (worker, stream): (Option<Arc<WorkerBuild>>, &str),
) -> PyResult<Invocation<'py>> {
    let project_dir: Bound<'py, PyAny> = match native_field(request, "project_dir")? {
        directory if !directory.is_none() => directory,
        _ => std::env::current_dir()?.into_pyobject(py)?,
    };
    let use_color: bool =
        !native_field(request, "no_color")?.extract::<bool>()? && stdout_supports_color(py)?;
    let style: CliStyle = CliStyle { use_color };
    let stream: Bound<'py, PyAny> = py.import("sys")?.getattr(stream)?;
    let progress: Bound<'py, PlanningProgressReporter> = progress_reporter(&stream, style)?;
    checked_step(DISCOVERING)?;
    progress.get().start(py, "Discovering project...")?;
    let supplied: Bound<'py, PyAny> = native_field(request, "discovered_inputs")?;
    let discovered: Bound<'py, PyAny> = if supplied.is_none() {
        discover_project_inputs(py, &DiscoveryRequest::of(&project_dir)?)?
    } else {
        supplied
    };
    progress.get().complete(py, "Discovered project.")?;
    reject_unit_test_selectors(
        &native_field(request, "select")?,
        &native_field(request, "exclude")?,
        &discovered.clone(),
    )?;
    let mut destination: Bound<'py, PyAny> = native_field(request, "destination_target_name")?;
    if destination.is_none() {
        destination = resolve_target_name(
            py,
            &native_field(&discovered, "project_config")?,
            &native_field(&discovered, "local_config")?,
            &py.None().into_bound(py),
        )
        .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    }
    if destination.is_none() {
        return Err(user_error(py, NO_DESTINATION));
    }
    let destination: String = destination.extract()?;
    let origin: String = native_field(request, "origin_target_name")?.extract()?;
    let targets: (&str, &str) = (&origin, &destination);
    validate_clone_target_names(
        targets,
        &configured_target_names(
            &native_field(&discovered, "project_config")?,
            &native_field(&discovered, "local_config")?,
        )?,
    )
    .map_err(|error| target_error(py, error))?;
    let policy: (bool, bool) = (
        clone_policy(&discovered, (&origin, "allow_as_clone_origin"))?,
        clone_policy(&discovered, (&destination, "allow_as_clone_destination"))?,
    );
    validate_clone_policy(targets, policy).map_err(|error| target_error(py, error))?;
    let adapter_name: Bound<'py, PyAny> = resolve_effective_adapter_name(
        &native_field(&discovered, "project_config")?,
        &native_field(&discovered, "local_config")?,
    )?;
    let adapter: Bound<'py, PyAny> = resolve_cli_adapter(&adapter_name, &project_dir)?;
    Ok(Invocation {
        project_dir,
        discovered,
        adapter_name: adapter_name.extract()?,
        adapter,
        destination,
        style,
        stream,
        worker,
    })
}

/// `work` on a connection to the destination, which is closed after it, whether or not it succeeded.
fn connected<'py, T>(
    request: &Bound<'py, PyAny>,
    invocation: &Invocation<'py>,
    work: impl FnOnce((&Bound<'py, PyAny>, &Bound<'py, PyAny>)) -> PyResult<T>,
) -> PyResult<T> {
    let (config, connection) = connect(request, invocation)?;
    let outcome: PyResult<T> = work((&config, &connection));
    let closed: PyResult<Bound<'py, PyAny>> =
        invocation.adapter.call_method1("close", (&connection,));
    let value: T = outcome?;
    closed?;
    Ok(value)
}

/// The destination's resolved connection config.
fn destination_config<'py>(
    request: &Bound<'py, PyAny>,
    invocation: &Invocation<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    project_connection_config(
        &invocation.discovered,
        (
            &invocation.project_dir,
            &text(request.py(), &invocation.destination),
        ),
        (&native_field(request, "cli_vars")?, true),
        ConnectionRole::Writer,
    )
}

/// Resolve the destination connection config and connect, returning both.
fn connect<'py>(
    request: &Bound<'py, PyAny>,
    invocation: &Invocation<'py>,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let py: Python<'py> = request.py();
    let config: Bound<'py, PyAny> = destination_config(request, invocation)?;
    let progress: Bound<'py, PlanningProgressReporter> =
        progress_reporter(&invocation.stream, invocation.style)?;
    progress
        .get()
        .start(py, &format!("Connecting to {}...", invocation.adapter_name))?;
    start_phase(py, CONNECTED_PHASE)?;
    let started: Instant = checked_step(CONNECTING)?;
    let connection: Bound<'py, PyAny> = within(
        &lifecycle(py, ("clone", "clone_target_connection"))?,
        |_| invocation.adapter.call_method1("connect", (&config,)),
    )
    .map_err(|error| connection_failure(&invocation.adapter, &error))?;
    publish_invocation_phase(
        py,
        &InvocationPhase {
            count: Some(1),
            name: Some(invocation.adapter_name.clone()),
            ..phase_since(CONNECTED_PHASE, started)
        },
    )?;
    let summary: String = format!(
        "{}  ({:.2}s)",
        invocation.adapter_name,
        started.elapsed().as_secs_f64()
    );
    progress.get().complete_styled(
        py,
        &format_phase_line(invocation.style, true, ("Warehouse connected", &summary)),
    )?;
    Ok((config, connection))
}

/// Run the clone pipeline, reading through `reads` when given and else over `connection`, and refuse an empty selection.
fn prepare<'py>(
    request: &Bound<'py, PyAny>,
    invocation: &Invocation<'py>,
    (config, connection): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    reads: Option<Bound<'py, PlannerReads>>,
) -> PyResult<(Bound<'py, PyAny>, PhaseTimings)> {
    let py: Python<'py> = request.py();
    let progress: Bound<'py, PlanningProgressReporter> =
        progress_reporter(&invocation.stream, invocation.style)?;
    let started: Instant = Instant::now();
    let prepared: PyResult<(Bound<'py, PyAny>, PhaseTimings)> =
        within(&lifecycle(py, ("project", "project_compile"))?, |_| {
            progress.get().on_message(py, "Preparing clone plan...")?;
            let resolver: Bound<'py, PyAny> = resolve_external_sql_reference_resolver(
                invocation.project_dir.clone(),
                invocation.discovered.clone(),
            )?;
            let destination_connection: Bound<'py, PyAny> = new_record_with(
                py,
                RecordId::ClonePipelineConnection,
                &[("config", config.clone()), ("handle", connection.clone())],
            )?;
            let options: Bound<'py, PyAny> = new_record_with(
                py,
                RecordId::ClonePipelineOptions,
                &[
                    (
                        "no_sql_validation",
                        native_field(request, "no_sql_validation")?,
                    ),
                    ("select", native_field(request, "select")?),
                    ("exclude", native_field(request, "exclude")?),
                    ("cli_vars", native_field(request, "cli_vars")?),
                ],
            )?;
            let prepared: (Bound<'py, PyAny>, PhaseTimings) = timed_clone_pipeline(
                &ClonePipeline {
                    discovered: invocation.discovered.clone(),
                    adapter: invocation.adapter.clone(),
                    connection: destination_connection,
                    options,
                    resolver,
                    reads,
                },
                (
                    &native_field(request, "origin_target_name")?,
                    &text(py, &invocation.destination),
                ),
            )?;
            progress.get().on_message(
                py,
                &format!(
                    "Prepared clone plan. ({:.2}s)",
                    started.elapsed().as_secs_f64()
                ),
            )?;
            Ok(prepared)
        });
    let (pipeline, timings) =
        prepared.or_else(|error| progress.get().finish(py, false).and(Err(error)))?;
    if destination_entry_count(&pipeline)? == 0 {
        return Err(user_error(py, NOTHING_TO_CLONE));
    }
    Ok((pipeline, timings))
}

/// Prepare, announce and execute the clone with an open destination connection.
fn clone<'py>(
    request: &Bound<'py, PyAny>,
    invocation: &Invocation<'py>,
    (config, connection): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>, PhaseTimings)> {
    start_phase(request.py(), PLANNED_PHASE)?;
    let (pipeline, mut timings) = prepare(request, invocation, (config, connection), None)?;
    let planned: usize = destination_entry_count(&pipeline)?;
    publish_invocation_phase(
        request.py(),
        &InvocationPhase {
            phase: PLANNED_PHASE,
            duration_ms: timings
                .iter()
                .find(|(phase, _)| phase == PLANNING_PHASE)
                .map(|(_, seconds)| seconds * 1000.0),
            count: Some(i64::try_from(planned).unwrap_or(i64::MAX)),
            name: Some(format!("{planned} selected")),
            detail: None,
            started: false,
        },
    )?;
    let origin: String = native_field(request, "origin_target_name")?.extract()?;
    write_line(
        &invocation.stream,
        &render_clone_header(
            (&origin, &invocation.destination),
            planned,
            invocation.style,
        ),
    )?;
    let (result, elapsed) =
        execute_clone_plan(request, invocation, (&pipeline, config, connection))?;
    timings.push((EXECUTION_PHASE.to_owned(), elapsed));
    Ok((pipeline, result, timings))
}

/// Log each clone phase's duration for `--debug`, the way compile phases are reported.
fn log_phase_timings(py: Python<'_>, timings: &[(String, f64)]) -> PyResult<()> {
    let logger: Bound<'_, PyAny> = imported(py, "logging", "getLogger")?.call1((CLONE_LOGGER,))?;
    for (phase, seconds) in timings {
        logger.call_method1("debug", (format!("Clone timing  {phase}  {seconds:.3}s"),))?;
    }
    Ok(())
}

/// Run one `sqb clone` request.
#[pyfunction]
#[pyo3(signature = (*, request))]
pub(crate) fn run_clone_command(py: Python<'_>, request: &Bound<'_, PyAny>) -> PyResult<i32> {
    run_clone(py, request, None)
}

/// Run one clone request; a server run's `worker` records each item as a run node.
pub(crate) fn run_clone(
    py: Python<'_>,
    request: &Bound<'_, PyAny>,
    worker: Option<Arc<WorkerBuild>>,
) -> PyResult<i32> {
    let invocation: Invocation<'_> = invocation(py, request, (worker, "stdout"))?;
    let (pipeline, result, timings) = connected(request, &invocation, |connected| {
        clone(request, &invocation, connected)
    })?;
    log_phase_timings(py, &timings)?;
    let elapsed: f64 = timings
        .iter()
        .find(|(phase, _)| phase == EXECUTION_PHASE)
        .map_or(0.0, |(_, seconds)| *seconds);
    let items: Vec<CloneItemText> = native_field(&result, "item_results")?
        .try_iter()?
        .map(|item| clone_item_text(&item?))
        .collect::<PyResult<_>>()?;
    for line in render_clone_completion(&items, Some(elapsed), invocation.style).lines() {
        write_line(&invocation.stream, line)?;
    }
    let phase_timings: Bound<'_, PyDict> = PyDict::new(py);
    for (phase, seconds) in &timings {
        phase_timings.set_item(phase, seconds)?;
    }
    let resource_types: Bound<'_, PyDict> = PyDict::new(py);
    for (name, resource_type) in resource_types_by_name(&pipeline)? {
        resource_types.set_item(name, resource_type)?;
    }
    let payload: Bound<'_, PyAny> = format_clone_execution_json(
        py,
        result.clone(),
        resource_types.into_any(),
        Some(phase_timings),
    )
    .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    write_execution_json_output(
        py,
        payload,
        PyBool::new(py, false)
            .to_owned()
            .into_any()
            .extract::<bool>()?,
        native_field(request, "json_output_path")?,
    )
    .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    Ok(clone_exit_code(&items))
}

/// What one clone request would do, planned without running it: its origin, destination and each relation it would copy or recreate. It changes nothing and plans from the `synced` state when given, opening no connection, with a `synced_copy` section saying when that state synced and what stays unknown until the run, and else reads the warehouse live; its progress goes to stderr.
pub(crate) fn clone_plan_document(
    py: Python<'_>,
    request: &Bound<'_, PyAny>,
    synced: Option<Arc<WarehouseState>>,
) -> PyResult<serde_json::Value> {
    let invocation: Invocation<'_> = invocation(py, request, (None, "stderr"))?;
    let (pipeline, synced_copy) = match synced {
        Some(state) => {
            let synced: Arc<SyncedReads> = Arc::new(SyncedReads::new(state, false));
            let reads: Bound<'_, PlannerReads> =
                Bound::new(py, PlannerReads::new(synced.clone()))?;
            let config: Bound<'_, PyAny> = destination_config(request, &invocation)?;
            let (pipeline, _) = prepare(
                request,
                &invocation,
                (&config, &py.None().into_bound(py)),
                Some(reads),
            )?;
            let copy = serde_json::json!({
                "synced_at": synced.synced_at(),
                "cursor_window_starts": {},
                "unknown_until_run": synced.unknowns_after(&CLONE_PREVIEW_UNKNOWNS),
            });
            (pipeline, Some(copy))
        }
        None => {
            let (pipeline, _) = connected(request, &invocation, |connected| {
                prepare(request, &invocation, connected, None)
            })?;
            (pipeline, None)
        }
    };
    let zero_copy: bool = !native_field(request, "hard_copy")?.is_truthy()?
        && invocation
            .adapter
            .call_method0("supports_zero_copy_clone")?
            .is_truthy()?;
    let mut document = serde_json::json!({
        "command": "clone",
        "from": native_field(request, "origin_target_name")?.extract::<String>()?,
        "to": invocation.destination,
        "nodes": clone_plan_nodes(&pipeline, zero_copy)?,
    });
    if let Some(copy) = synced_copy {
        document["synced_copy"] = copy;
    }
    Ok(document)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(run_clone_command, module)?])?;
    Ok(())
}
