//! Cost finalization, runtime targets, the footer, execution JSON and phase timings.

use sqlbuild_python_output::build_progress::main::report_build_checks::report_build_checks;
use std::time::Instant;

use pyo3::exceptions::PyKeyboardInterrupt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use sqlbuild_core::build_command::main::build_exit_code::build_exit_code;
use sqlbuild_core::build_command::main::python_node_failed::python_node_failed;
use sqlbuild_core::build_command::main::render_phase_timings::render_phase_timings;
use sqlbuild_core::build_command::models::PhaseTimings;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_host::models::BuildExecutionResult;
use sqlbuild_host::models::BuildStatus;
use sqlbuild_python_base::native_host::types::ReadResult;
use sqlbuild_state::runs::models::{RunEnding, RunNodeCounts};

use crate::bindings::_helpers::build_command::execution::Outcome;
use crate::bindings::_helpers::build_command::execution::Preparation;
use crate::bindings::_helpers::build_command::execution::write_run_context;
use crate::bindings::_helpers::build_command::invocation::BuildContext;
use crate::bindings::_helpers::check::check_results::check_result_text;
use crate::bindings::_helpers::cli::failure_cause::{NodeFailure, report_node_failure};
use crate::bindings::_helpers::cost_report::degradation::RUN_END_SWEEP_SECONDS;
use crate::bindings::_helpers::cost_report::degradation::finalize_build_cost as finalize_cost;
use crate::bindings::_helpers::cost_report::degradation::finalize_build_cost_within as finalize_cost_within;
use crate::bindings::_helpers::cost_report::degradation::render_build_cost;
use crate::bindings::_helpers::cost_report::functions::cost_output_payload;
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_core::build_progress::main::first_failed_item::first_failed_item;
use sqlbuild_core::build_progress::main::format_build_footer::format_build_footer;
use sqlbuild_core::build_progress::models::BuildResultText;
use sqlbuild_core::build_progress::models::PythonNodeText;
use sqlbuild_core::check_command::models::{CheckResultText, CheckStatus};
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::build_command::main::boolean::boolean;
use sqlbuild_python_base::build_command::main::emit::emit;
use sqlbuild_python_base::build_command::main::joined::joined;
use sqlbuild_python_base::build_command::main::none::none;
use sqlbuild_python_base::build_command::main::text::text;
use sqlbuild_python_base::build_command::main::utc_now::utc_now;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_driver::main::setup::plan_has_executable_work::plan_has_executable_work;
use sqlbuild_python_compile::compile_driver::main::setup::project_target_settings::project_target_settings;
use sqlbuild_python_compile::compile_driver::models::TargetSettingsValues;
use sqlbuild_python_compile::compile_driver::types::OwnTableLocation;
use sqlbuild_python_compile::compile_outputs::main::write_python_check_runtime_target::write_python_check_runtime_target;
use sqlbuild_python_compile::compile_outputs::main::write_runtime_target::write_runtime_target;
use sqlbuild_python_front::cost_context::main::cost_aware::cost_aware;
use sqlbuild_python_front::discovery::constants::PAUSE_DYNAMIC;
use sqlbuild_python_front::discovery::main::project::configured_dynamic::configured_dynamic;
use sqlbuild_python_front::native_host::main::reports_cost_capability::reports_cost_capability;
use sqlbuild_python_front::native_host::models::Location;
use sqlbuild_python_output::build_progress::main::build_result_text::build_result_text;
use sqlbuild_python_output::build_progress::main::python_node_texts::python_node_texts;
use sqlbuild_python_output::result_output::main::results::format_build_execution_json::format_build_execution_json;
use sqlbuild_python_output::result_output::main::results::format_build_execution_json_with::format_build_execution_json_with;
use sqlbuild_python_output::result_output::main::results::write_execution_json_output::write_execution_json_output;
use sqlbuild_python_output::result_output::models::BuildJsonOptions;
use sqlbuild_python_planner::planner_strategy::main::audit_entries::audit_is_selected::audit_is_selected;
use sqlbuild_python_project::compiled_views::main::project::audits::audits;
use sqlbuild_python_project::native_host::main::runs_in_own_tables::runs_in_own_tables;
use sqlbuild_state::runs::constants::BUILD_COMMAND;
use std::collections::HashSet;

const SUCCESS_STATUS: &str = "success";
const SKIPPED_STATUS: &str = "skipped";
const CHECK_KIND: &str = "check";
const CHECK_WARNED: &str = "check warned";
const PENDING_MESSAGE: &str = "Build cost collection has not completed.";
const COST_HISTORY_TABLES: &str = "resource cost history";
pub(crate) const RUN_HISTORY_TABLES: &str = "run history";
pub(crate) const AUDIT_HISTORY_TABLES: &str = "audit history";
const DYNAMIC_PAUSE_TABLES: &str = "dynamic model pauses";
const INTERRUPTED_MESSAGE: &str = "Build was interrupted before cost collection completed.";
const DEFERRED_MESSAGE: &str = "Warehouse costs are collected after the run finishes.";
const COLLECTING_LINE: &str = "Collecting warehouse costs...\n";

/// How one cost finalization differs from a completed collection.
pub(crate) struct CostRequest<'py> {
    pub(crate) status: &'static str,
    pub(crate) started_at: Bound<'py, PyAny>,
    pub(crate) completed_at: Bound<'py, PyAny>,
    pub(crate) overrides: Vec<(&'static str, Bound<'py, PyAny>)>,
    /// Whether this build ran work whose costs it records, so a `preserve` target needs a schema for them.
    pub(crate) records_costs: bool,
}

/// `finalize_build_cost(BuildCostFinalization(...))`.
pub(crate) fn finalize_build_cost<'py>(
    context: &BuildContext<'py>,
    pipeline: &Bound<'py, PyAny>,
    cost: CostRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    finalize_cost(&cost_finalization(context, pipeline, cost)?)
}

/// Refuse with S105, before any warehouse write, when the target has no place for the cost history a build records.
pub(crate) fn require_cost_history_place(
    context: &BuildContext<'_>,
    project: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let adapter: Bound<'_, PyAny> = context.get("adapter")?;
    if !cost_aware(&adapter)? || !reports_cost_capability(&adapter)? {
        return Ok(());
    }
    project_target_settings(
        &context.get("discovered_inputs")?,
        project,
        (&context.get("connection_config")?, &adapter),
    )?
    .own_table_locations(&adapter, COST_HISTORY_TABLES)
    .map(|_| ())
}

/// Where a build keeps SQLBuild's own tables; with no place, S105 before any warehouse write when it writes one of them.
pub(crate) fn require_own_tables_place(
    context: &BuildContext<'_>,
    pipeline: &Bound<'_, PyAny>,
) -> PyResult<Option<Location>> {
    let py: Python<'_> = context.py();
    let adapter: Bound<'_, PyAny> = context.get("adapter")?;
    let discovered: Bound<'_, PyAny> = context.get("discovered_inputs")?;
    let project: Bound<'_, PyAny> = native_field(pipeline, "project")?;
    let written = || -> PyResult<Option<&'static str>> {
        let loader_owns_sources: bool = !context.get("loader_connection_config")?.is_none();
        if runs_in_own_tables(BUILD_COMMAND, (&adapter, pipeline), loader_owns_sources)? {
            return Ok(Some(RUN_HISTORY_TABLES));
        }
        let pause_dynamic: Bound<'_, PyAny> = configured_dynamic(
            &discovered,
            &context.request,
            &context.get("effective_project_dir")?,
        )?
        .into_iter()
        .find_map(|(name, value)| (name == PAUSE_DYNAMIC).then_some(value))
        .unwrap_or_else(|| boolean(py, false));
        plan_own_tables(
            &native_field(pipeline, "plan_output")?,
            native_field(&context.request, "run_audits")?.extract::<bool>()?,
            pause_dynamic,
        )
    };
    located(
        project_target_settings(
            &discovered,
            &project,
            (&context.get("connection_config")?, &adapter),
        )?
        .own_tables_place(&adapter, written)?,
    )
}

/// The audit history or dynamic pause tables a run of `plan` writes, if any.
pub(crate) fn plan_own_tables(
    plan: &Bound<'_, PyAny>,
    run_audits: bool,
    pause_dynamic: Bound<'_, PyAny>,
) -> PyResult<Option<&'static str>> {
    if run_audits && native_field(plan, "audit_entries")?.len()? > 0 {
        return Ok(Some(AUDIT_HISTORY_TABLES));
    }
    let held: Bound<'_, PyAny> = call_with(
        &host_entry(plan.py(), ExecutorHost::HeldDynamicNames)?,
        &[("plan", plan.clone()), (PAUSE_DYNAMIC, pause_dynamic)],
    )?;
    Ok((held.len()? > 0).then_some(DYNAMIC_PAUSE_TABLES))
}

/// Whether a selection runs any of the project's audits, before a plan exists.
pub(crate) fn selects_audits(
    project: &Bound<'_, PyAny>,
    selected: (&HashSet<ObjectKey>, &HashSet<String>),
) -> PyResult<bool> {
    for audit in audits(project)?.try_iter()? {
        if audit_is_selected(&audit?, selected)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A resolved own-tables place as a `Location`.
pub(crate) fn located(place: Option<OwnTableLocation<'_>>) -> PyResult<Option<Location>> {
    place
        .map(|(database, schema)| {
            Ok(Location {
                database: database.extract()?,
                schema: schema.extract()?,
            })
        })
        .transpose()
}

/// The `BuildCostFinalization` of one cost request.
fn cost_finalization<'py>(
    context: &BuildContext<'py>,
    pipeline: &Bound<'py, PyAny>,
    cost: CostRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = context.py();
    let project: Bound<'py, PyAny> = native_field(pipeline, "project")?;
    let adapter: Bound<'py, PyAny> = context.get("adapter")?;
    let target: TargetSettingsValues = project_target_settings(
        &context.get("discovered_inputs")?,
        &project,
        (&context.get("connection_config")?, &adapter),
    )?;
    let (target_database, target_schema) =
        if cost.records_costs && cost_aware(&adapter)? && reports_cost_capability(&adapter)? {
            target.own_table_locations(&adapter, COST_HISTORY_TABLES)?
        } else {
            target.node_locations(&adapter)?
        };
    let mut fields: Vec<(&str, Bound<'py, PyAny>)> = vec![
        ("project_dir", context.get("effective_project_dir")?),
        ("adapter_name", context.get("adapter_name")?),
        ("adapter", adapter),
        ("connection_config", context.get("connection_config")?),
        (
            "target_name",
            native_field(&project, "effective_target_name")?,
        ),
        ("target_database", target_database),
        ("target_schema", target_schema),
        ("run_id", native_field(&project, "run_id")?),
        ("build_status", text(py, cost.status)),
        ("started_at", cost.started_at),
        ("completed_at", cost.completed_at),
        (
            "config",
            context
                .get("discovered_inputs")?
                .getattr("project_config")?
                .getattr("cost")?,
        ),
        ("output_stream", context.stream.clone()),
        ("use_color", boolean(py, context.use_color)),
    ];
    if let Some(worker) = &context.worker {
        fields.push((
            "orchestration_run_id",
            text(py, &worker.run_id().to_string()),
        ));
    }
    fields.extend(cost.overrides);
    new_record_with(py, RecordId::BuildCostFinalization, &fields)
}

/// A finished build's cost: a worker's waits until its run has finished; the CLI sweeps briefly.
fn finished_build_cost<'py>(
    context: &BuildContext<'py>,
    pipeline: &Bound<'py, PyAny>,
    (status, started_at, completed_at): (&'static str, &Bound<'py, PyAny>, Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = context.py();
    let request = |overrides: Vec<(&'static str, Bound<'py, PyAny>)>| CostRequest {
        status,
        started_at: started_at.clone(),
        completed_at: completed_at.clone(),
        overrides,
        records_costs: true,
    };
    let adapter: Bound<'py, PyAny> = context.get("adapter")?;
    if !cost_aware(&adapter)? || !reports_cost_capability(&adapter)? {
        return finalize_build_cost(
            context,
            pipeline,
            request(vec![("render", boolean(py, false))]),
        );
    }
    if let Some(worker) = &context.worker {
        worker.defer_cost(&cost_finalization(
            context,
            pipeline,
            request(vec![("render", boolean(py, false))]),
        )?)?;
        return finalize_build_cost(
            context,
            pipeline,
            request(vec![
                ("collect", boolean(py, false)),
                ("render", boolean(py, false)),
                ("cost_status", cost_status(py, "PENDING")?),
                ("cost_message", text(py, DEFERRED_MESSAGE)),
            ]),
        );
    }
    emit(&context.stream, COLLECTING_LINE)?;
    finalize_cost_within(
        &cost_finalization(
            context,
            pipeline,
            request(vec![("render", boolean(py, false))]),
        )?,
        Some(RUN_END_SWEEP_SECONDS),
    )
}

fn cost_status<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    host_entry(py, ExecutorHost::CostStatus)?.getattr(name)
}

/// Record a pending cost state before execution starts.
pub(crate) fn record_pending_cost<'py>(
    context: &BuildContext<'py>,
    pipeline: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = context.py();
    let started_at: Bound<'py, PyAny> = utc_now(py)?;
    finalize_build_cost(
        context,
        pipeline,
        CostRequest {
            status: "running",
            started_at: started_at.clone(),
            completed_at: started_at.clone(),
            overrides: vec![
                ("collect", boolean(py, false)),
                ("render", boolean(py, false)),
                ("cost_status", cost_status(py, "PENDING")?),
                ("cost_message", text(py, PENDING_MESSAGE)),
            ],
            records_costs: true,
        },
    )?;
    Ok(started_at)
}

/// Retain cost collection elapsed time on the active timing tracker.
fn finish_cost_timing(context: &BuildContext<'_>, started: Instant) -> f64 {
    let elapsed: f64 = started.elapsed().as_secs_f64();
    let _ = context.tracker.setattr("cost_collection_seconds", elapsed);
    elapsed
}

fn style(context: &BuildContext<'_>) -> CliStyle {
    CliStyle {
        use_color: context.use_color,
    }
}

fn write_timings(context: &BuildContext<'_>, timings: &PhaseTimings) -> PyResult<()> {
    emit(
        &context.stream,
        &render_phase_timings(timings, style(context)),
    )
}

/// Write the phases the tracker measured before an exceptional exit, to stderr without colour.
pub(crate) fn write_partial_timings(py: Python<'_>, tracker: &Bound<'_, PyAny>) -> PyResult<()> {
    let snapshot: Bound<'_, PyAny> = tracker.call_method0("snapshot")?;
    let seconds =
        |name: &str| -> PyResult<Option<f64>> { native_field(&snapshot, name)?.extract() };
    let timings: PhaseTimings = PhaseTimings {
        compile_seconds: seconds("compile_seconds")?,
        planning_seconds: seconds("planning_seconds")?,
        connection_preparation_seconds: seconds("connection_preparation_seconds")?,
        schema_preparation_seconds: seconds("schema_preparation_seconds")?,
        execution_seconds: seconds("execution_seconds")?,
        cost_collection_seconds: seconds("cost_collection_seconds")?,
        total_seconds: seconds("total_seconds")?,
    };
    emit(
        &py.import("sys")?.getattr("stderr")?,
        &render_phase_timings(&timings, CliStyle { use_color: false }),
    )
}

fn cost_payload<'py>(py: Python<'py>, record: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    if record.is_none() {
        return Ok(none(py));
    }
    cost_output_payload(py, &record.clone())
        .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))
}

fn run_id_for<'py>(
    pipeline: &Bound<'py, PyAny>,
    record: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if record.is_none() {
        return Ok(none(pipeline.py()));
    }
    native_field(pipeline, "project")?.getattr("run_id")
}

fn write_json(context: &BuildContext<'_>, payload: Bound<'_, PyAny>) -> PyResult<()> {
    write_execution_json_output(
        context.py(),
        payload,
        native_field(&context.request, "json_output")?.extract()?,
        native_field(&context.request, "json_output_path")?,
    )
}

/// Persist and emit a completed zero-cost record when the plan has no work.
fn finalize_no_work(context: &BuildContext<'_>, pipeline: &Bound<'_, PyAny>) -> PyResult<bool> {
    let py: Python<'_> = context.py();
    let plan: Bound<'_, PyAny> = native_field(pipeline, "plan_output")?;
    if plan_has_executable_work(&plan, &native_field(pipeline, "python_plan_entries")?)
        .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?
        .is_truthy()?
    {
        return Ok(false);
    }
    if context.verbose {
        write_run_context(context, pipeline)?;
    }
    let completed_at: Bound<'_, PyAny> = utc_now(py)?;
    let record: Bound<'_, PyAny> = finalize_build_cost(
        context,
        pipeline,
        CostRequest {
            status: SUCCESS_STATUS,
            started_at: completed_at.clone(),
            completed_at,
            overrides: vec![
                ("collect", boolean(py, false)),
                ("had_executable_work", boolean(py, false)),
            ],
            records_costs: false,
        },
    )?;
    let result: Bound<'_, PyAny> = call_with(
        &host_entry(py, ExecutorHost::BuildExecutionResult)?,
        &[(
            "status",
            host_entry(py, ExecutorHost::BuildStatus)?.getattr("SUCCESS")?,
        )],
    )?;
    let payload: Bound<'_, PyAny> = format_build_execution_json(
        &BuildExecutionResult::read(&result)?,
        &BuildJsonOptions {
            command: Some(context.command_name()?),
            execution_succeeded: false,
        },
        (
            plan,
            (None, None),
            (
                Some(run_id_for(pipeline, &record)?).filter(|value| !value.is_none()),
                Some(cost_payload(py, &record)?).filter(|value| !value.is_none()),
            ),
        ),
    )
    .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    write_json(context, payload)?;
    Ok(true)
}

/// Finalize a build without executable work, with verbose phase timings.
pub(crate) fn finalize_no_work_with_timings(
    context: &BuildContext<'_>,
    pipeline: &Bound<'_, PyAny>,
) -> PyResult<bool> {
    let cost_started: Instant = Instant::now();
    let finalized: PyResult<bool> = finalize_no_work(context, pipeline);
    let cost_seconds: f64 = finish_cost_timing(context, cost_started);
    let finalized: bool = finalized?;
    if finalized && context.verbose {
        write_timings(
            context,
            &PhaseTimings {
                compile_seconds: native_field(pipeline, "compile_seconds")?.extract()?,
                planning_seconds: native_field(pipeline, "planning_seconds")?.extract()?,
                cost_collection_seconds: Some(cost_seconds),
                total_seconds: Some(context.started.elapsed().as_secs_f64()),
                ..PhaseTimings::default()
            },
        )?;
    }
    Ok(finalized)
}

/// Persist failed or interrupted cost state without masking the active error.
pub(crate) fn finalize_exceptional_cost(
    context: &BuildContext<'_>,
    pipeline: &Bound<'_, PyAny>,
    (started_at, error): (&Bound<'_, PyAny>, &PyErr),
) {
    let py: Python<'_> = context.py();
    let cost_started: Instant = Instant::now();
    let interrupted: bool = error.is_instance_of::<PyKeyboardInterrupt>(py);
    let _ = (|| -> PyResult<Bound<'_, PyAny>> {
        finalize_build_cost(
            context,
            pipeline,
            CostRequest {
                status: if interrupted { "interrupted" } else { "failed" },
                started_at: started_at.clone(),
                completed_at: utc_now(py)?,
                overrides: vec![
                    ("collect", boolean(py, !interrupted)),
                    ("render", boolean(py, false)),
                    ("cost_status", cost_status(py, "PARTIAL")?),
                    ("cost_message", text(py, INTERRUPTED_MESSAGE)),
                ],
                records_costs: true,
            },
        )
    })();
    let _ = finish_cost_timing(context, cost_started);
}

fn any_failed(
    results: &Bound<'_, PyAny>,
    failed: impl Fn(&Bound<'_, PyAny>) -> PyResult<bool>,
) -> PyResult<bool> {
    for result in results.try_iter()? {
        if failed(&result?)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A Python check result as the footer counts it: failed, warned, skipped or succeeded.
fn check_node_text(check: &CheckResultText) -> PythonNodeText {
    let message: Option<String> = check
        .error_message
        .clone()
        .or_else(|| check.message.clone());
    if check.status == CheckStatus::Skip {
        return PythonNodeText {
            name: check.name.clone(),
            kind: CHECK_KIND.to_owned(),
            status: SKIPPED_STATUS.to_owned(),
            warnings: Vec::new(),
            error_message: None,
            skip_reason: message,
        };
    }
    PythonNodeText {
        name: check.name.clone(),
        kind: CHECK_KIND.to_owned(),
        status: if check.status == CheckStatus::Fail {
            "failed"
        } else {
            SUCCESS_STATUS
        }
        .to_owned(),
        warnings: if check.status == CheckStatus::Warn {
            vec![message.clone().unwrap_or_else(|| CHECK_WARNED.to_owned())]
        } else {
            Vec::new()
        },
        error_message: message,
        skip_reason: None,
    }
}

/// A completed build's footer node counts, and `Raised` when it failed without a failed node.
pub(crate) fn finished_run(
    outcome: &Outcome<'_>,
    check_results: &Bound<'_, PyAny>,
) -> PyResult<(RunNodeCounts, RunEnding)> {
    let result = &outcome.result;
    let mut counts: RunNodeCounts = RunNodeCounts {
        succeeded: result.success_count,
        warned: result.warning_count,
        failed: result.failure_count,
        skipped: result.skipped_count,
        not_started: 0,
    };
    for node in outcome.python_results.try_iter()? {
        let node: Bound<'_, PyAny> = node?;
        let status: String = native_field(&node, "status")?.str()?.extract()?;
        counts = counts.with_python_node(&status, native_field(&node, "warning_messages")?.len()?);
    }
    for check in check_results.try_iter()? {
        let check: PythonNodeText = check_node_text(&check_result_text(&check?)?);
        counts = counts.with_python_node(&check.status, check.warnings.len());
    }
    let ending: RunEnding = if result.status != BuildStatus::Success && counts.failed == 0 {
        RunEnding::Raised
    } else {
        RunEnding::Completed
    };
    Ok((counts, ending))
}

/// Persist and render a completed direct build and return its exit code.
pub(crate) fn complete_direct_build<'py>(
    context: &BuildContext<'py>,
    pipeline: &Bound<'py, PyAny>,
    (preparation, outcome, check_results): (&Preparation<'py>, &Outcome<'py>, &Bound<'py, PyAny>),
    started_at: &Bound<'py, PyAny>,
) -> PyResult<i32> {
    let py: Python<'py> = context.py();
    let completed_at: Bound<'py, PyAny> = utc_now(py)?;
    let result = &outcome.result;
    let plan: Bound<'py, PyAny> = native_field(pipeline, "plan_output")?;
    let succeeded: bool = result.status == BuildStatus::Success;
    let python_failed: bool = any_failed(&outcome.python_results, |result| {
        Ok(python_node_failed(
            &native_field(result, "status")?.str()?.extract::<String>()?,
        ))
    })?;
    let checks_failed: bool = any_failed(check_results, |result| {
        native_field(result, "failed")?.is_truthy()
    })?;
    let exit_code: i32 = build_exit_code(succeeded, (python_failed, checks_failed));
    if let Some(worker) = &context.worker {
        worker.ignored_audit_failures(result.ignored_audit_failure_count);
        report_build_checks(py, worker, &outcome.executor_result)?;
    }
    let target_dir: Bound<'py, PyAny> =
        joined(&context.get("effective_project_dir")?, &["target"])?;
    write_runtime_target(&target_dir, &plan, result)?;
    write_python_check_runtime_target(&target_dir, check_results)?;
    let checks: Vec<PythonNodeText> = check_results
        .try_iter()?
        .map(|check| Ok(check_node_text(&check_result_text(&check?)?)))
        .collect::<PyResult<_>>()?;
    let result_text: BuildResultText = build_result_text(py, result)?;
    let python: Vec<PythonNodeText> = python_node_texts(
        Some(&outcome.python_results.clone()).filter(|value| !value.is_none()),
        checks,
    )?;
    if exit_code != 0
        && let Some(failed) = first_failed_item(&result_text, &python)
    {
        report_node_failure(NodeFailure {
            error_code: failed.code,
            message: failed.message.unwrap_or(failed.reason),
        });
    }
    let footer: String = format_build_footer(
        &result_text,
        &python,
        native_field(&preparation.callbacks, "elapsed")?.extract::<f64>()?,
        style(context),
    );
    emit(&context.stream, &format!("\n{footer}\n"))?;
    let cost_started: Instant = Instant::now();
    let record: PyResult<Bound<'py, PyAny>> = finished_build_cost(
        context,
        pipeline,
        (
            if exit_code == 0 {
                SUCCESS_STATUS
            } else {
                "failed"
            },
            started_at,
            completed_at,
        ),
    );
    let cost_seconds: f64 = finish_cost_timing(context, cost_started);
    let record: Bound<'py, PyAny> = record?;
    let payload: Bound<'py, PyAny> = format_build_execution_json_with(
        py,
        result,
        Some(keywords(
            py,
            &[
                ("plan", plan),
                ("python_node_results", outcome.python_results.clone()),
                ("python_check_results", check_results.clone()),
                ("command", text(py, &context.command_name()?)),
                ("run_id", run_id_for(pipeline, &record)?),
                ("cost", cost_payload(py, &record)?),
                ("execution_succeeded", boolean(py, exit_code == 0)),
            ],
        )?),
    )
    .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    write_json(context, payload)?;
    render_build_cost(&record, &context.stream, context.use_color)?;
    if context.verbose {
        let timings = &result.timings;
        write_timings(
            context,
            &PhaseTimings {
                compile_seconds: native_field(pipeline, "compile_seconds")?.extract()?,
                planning_seconds: native_field(pipeline, "planning_seconds")?.extract()?,
                connection_preparation_seconds: timings.connection_preparation_seconds,
                schema_preparation_seconds: timings.schema_preparation_seconds,
                execution_seconds: timings.execution_seconds,
                cost_collection_seconds: Some(cost_seconds),
                total_seconds: Some(context.started.elapsed().as_secs_f64()),
            },
        )?;
    }
    Ok(exit_code)
}
