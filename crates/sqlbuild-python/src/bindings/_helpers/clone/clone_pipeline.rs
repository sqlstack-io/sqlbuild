//! Compile the origin and destination environments of a clone and plan it.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyTuple};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_planner::live_reads::models::LiveReads;
use sqlbuild_python_planner::planner_warehouse::models::PlannerReads;

use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::boundary::models::Request;
use sqlbuild_python_base::invocation_phases::constants::COMPILED_PHASE;
use sqlbuild_python_base::invocation_phases::main::phase_since::phase_since;
use sqlbuild_python_base::invocation_phases::main::start_phase::start_phase;
use sqlbuild_python_base::invocation_phases::models::InvocationPhase;
use sqlbuild_python_base::native_host::main::publish_invocation_phase::publish_invocation_phase;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_driver::main::setup::build_compiled_project::build_compiled_project;
use sqlbuild_python_compile::compile_driver::models::CompiledProjectRequest;
use sqlbuild_python_front::contracts::main::resolve_target_config::resolve_target_config;
use sqlbuild_python_planner::planner_entries::main::plans::timed_clone_planning::timed_clone_planning;
use sqlbuild_python_planner::planner_entries::types::PhaseTimings;
use sqlbuild_python_planner::planner_phases::constants::COMPILING;
use sqlbuild_python_planner::planner_phases::main::timing::checked_step::checked_step;

/// The phase name of one target compile, before the target name.
const COMPILE_PHASE_PREFIX: &str = "compile_";

/// The `ClonePipelineResult` fields after the two projects, in `timed_clone_planning` order.
const PLANNED_FIELDS: [&str; 8] = [
    "clone_plan",
    "destination_source_entries",
    "destination_model_entries",
    "destination_seed_entries",
    "destination_function_entries",
    "origin_model_entries",
    "origin_seed_entries",
    "origin_source_entries",
];

/// The discovered project, adapter, destination connection, options and reference resolver, and the reads planning goes through: a location preview's over its synced copy, else live over the connection.
pub(crate) struct ClonePipeline<'py> {
    pub(crate) discovered: Bound<'py, PyAny>,
    pub(crate) adapter: Bound<'py, PyAny>,
    pub(crate) connection: Bound<'py, PyAny>,
    pub(crate) options: Bound<'py, PyAny>,
    pub(crate) resolver: Bound<'py, PyAny>,
    pub(crate) reads: Option<Bound<'py, PlannerReads>>,
}

/// Compiled environments by target name, so each target a clone reads compiles once.
type Environments<'py> = Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>;

/// The compiled project of `target_name` among `compiled`.
fn environment<'py>(
    compiled: &Environments<'py>,
    target_name: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    for (name, project) in compiled {
        if name.eq(target_name)? {
            return Ok(project.clone());
        }
    }
    Err(pyo3::exceptions::PyKeyError::new_err(
        target_name.clone().unbind(),
    ))
}

/// One target's compiled project without SQL validation or column inference, which clone never reads.
fn compiled_environment<'py>(
    pipeline: &ClonePipeline<'py>,
    target_name: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = target_name.py();
    let options: &Bound<'py, PyAny> = &pipeline.options;
    build_compiled_project(
        py,
        CompiledProjectRequest {
            selected_target: target_name.extract()?,
            resolved_connection: native_field(&pipeline.connection, "config")?.unbind(),
            no_sql_validation: true,
            skip_column_inference: true,
            analysis_selection: new_record_with(
                py,
                RecordId::CompileAnalysisSelection,
                &[("no_cache", native_field(options, "no_cache")?)],
            )?
            .unbind(),
            cli_vars: native_field(options, "cli_vars")?.unbind(),
            external_sql_reference_resolver: pipeline.resolver.clone().unbind(),
            ..CompiledProjectRequest::of(&pipeline.discovered, &pipeline.adapter)?
        },
    )
}

/// The target whose sources a target reads: its `defer_sources_to`, or itself.
fn read_target_name<'py>(
    discovered: &Bound<'py, PyAny>,
    target_name: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = target_name.py();
    let deferred: Bound<'py, PyAny> = resolve_target_config(
        py,
        &native_field(discovered, "project_config")?,
        &native_field(discovered, "local_config")?,
        target_name,
    )?
    .getattr("defer_sources_to")?;
    if deferred.is_truthy()? {
        return Ok(deferred);
    }
    Ok(target_name.clone())
}

/// The reads the pipeline plans through: its own, else live over its destination connection.
fn reads<'py>(pipeline: &ClonePipeline<'py>) -> PyResult<Bound<'py, PyAny>> {
    if let Some(reads) = &pipeline.reads {
        return Ok(reads.clone().into_any());
    }
    Ok(LiveReads::new(
        &pipeline.adapter,
        &native_field(&pipeline.connection, "handle")?,
        None,
    )
    .handle(pipeline.adapter.py())?
    .into_any())
}

/// Compile both environments, plan the clone and return the `ClonePipelineResult`.
pub(crate) fn prepared_clone_pipeline<'py>(
    pipeline: &ClonePipeline<'py>,
    targets: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyAny>> {
    Ok(timed_clone_pipeline(pipeline, targets)?.0)
}

/// `prepared_clone_pipeline`, with each phase's name and seconds in order.
pub(crate) fn timed_clone_pipeline<'py>(
    pipeline: &ClonePipeline<'py>,
    (origin_target, destination_target): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<(Bound<'py, PyAny>, PhaseTimings)> {
    let mut timings: PhaseTimings = Vec::new();
    let py: Python<'py> = origin_target.py();
    let origin_reads: Bound<'py, PyAny> = read_target_name(&pipeline.discovered, origin_target)?;
    let destination_reads: Bound<'py, PyAny> =
        read_target_name(&pipeline.discovered, destination_target)?;
    let mut compiled: Environments<'py> = Vec::new();
    for target in [
        origin_target,
        destination_target,
        &origin_reads,
        &destination_reads,
    ] {
        if environment(&compiled, target).is_err() {
            start_phase(py, COMPILED_PHASE)?;
            let started = checked_step(&format!("{COMPILING} for {}", target.str()?))?;
            compiled.push((target.clone(), compiled_environment(pipeline, target)?));
            publish_invocation_phase(
                py,
                &InvocationPhase {
                    name: Some(target.str()?.to_string()),
                    ..phase_since(COMPILED_PHASE, started)
                },
            )?;
            timings.push((
                format!("{COMPILE_PHASE_PREFIX}{}", target.str()?),
                started.elapsed().as_secs_f64(),
            ));
        }
    }
    let origin_project: Bound<'py, PyAny> = environment(&compiled, origin_target)?;
    let destination_project: Bound<'py, PyAny> = environment(&compiled, destination_target)?;
    let origin_source_project: Bound<'py, PyAny> = environment(&compiled, &origin_reads)?;
    let destination_source_project: Bound<'py, PyAny> = environment(&compiled, &destination_reads)?;
    let (planned, planning_timings): (Bound<'py, PyTuple>, PhaseTimings) = timed_clone_planning(
        py,
        Some(keywords(
            py,
            &[
                ("project", destination_project.clone()),
                ("select", native_field(&pipeline.options, "select")?),
                ("exclude", native_field(&pipeline.options, "exclude")?),
                ("dialect", Dialect::of(&pipeline.adapter)?.into_any()),
                ("reads", reads(pipeline)?),
                ("origin_project", origin_project.clone()),
                ("origin_source_project", origin_source_project),
                ("destination_source_project", destination_source_project),
            ],
        )?),
    )?;
    timings.extend(planning_timings);
    let mut fields: Vec<(&str, Bound<'py, PyAny>)> = vec![
        ("origin_project", origin_project),
        ("destination_project", destination_project),
    ];
    for (index, name) in PLANNED_FIELDS.iter().enumerate() {
        fields.push((*name, planned.get_item(index)?));
    }
    Ok((
        new_record_with(py, RecordId::ClonePipelineResult, &fields)?,
        timings,
    ))
}

/// Run a clone pipeline with explicit compilation controls.
#[pyfunction]
#[pyo3(signature = (**request))]
pub(crate) fn run_clone_pipeline_with_options<'py>(
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let request: Request<'_, 'py> = Request::new("run_clone_pipeline_with_options", request)?;
    let py: Python<'py> = request.py();
    prepared_clone_pipeline(
        &ClonePipeline {
            discovered: request.get("discovered_inputs")?,
            adapter: request.get("adapter")?,
            connection: request.get("destination_connection")?,
            options: request.get("options")?,
            resolver: request
                .optional("external_sql_reference_resolver")?
                .unwrap_or_else(|| py.None().into_bound(py)),
            reads: None,
        },
        (
            &request.get("origin_target_name")?,
            &request.get("destination_target_name")?,
        ),
    )
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(run_clone_pipeline_with_options, module)?],
    )?;
    Ok(())
}
