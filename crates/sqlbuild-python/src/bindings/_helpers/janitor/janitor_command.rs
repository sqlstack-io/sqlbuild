//! `sqb janitor`: preview stale warehouse objects, confirm, and clean them up.

use pyo3::IntoPyObject;
use pyo3::exceptions::{PyKeyboardInterrupt, PyValueError};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyModule, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyDictMethods};
use pyo3::wrap_pyfunction;
use sqlbuild_cli::diff_report::errors::DiffUserError;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_core::janitor_text::errors::JanitorSettingsError;
use sqlbuild_core::janitor_text::main::format_janitor_json::format_janitor_json;
use sqlbuild_core::janitor_text::main::janitor_confirmation_phrase::janitor_confirmation_phrase;
use sqlbuild_core::janitor_text::main::janitor_confirmation_prompt::janitor_confirmation_prompt;
use sqlbuild_core::janitor_text::main::janitor_disabled_text::janitor_disabled_text;
use sqlbuild_core::janitor_text::main::janitor_item_counts::janitor_item_counts;
use sqlbuild_core::janitor_text::main::janitor_nothing_to_do_text::janitor_nothing_to_do_text;
use sqlbuild_core::janitor_text::main::janitor_plan_has_work::janitor_plan_has_work;
use sqlbuild_core::janitor_text::main::janitor_preview_complete_text::janitor_preview_complete_text;
use sqlbuild_core::janitor_text::main::janitor_preview_start_text::janitor_preview_start_text;
use sqlbuild_core::janitor_text::main::render_janitor_completion::render_janitor_completion;
use sqlbuild_core::janitor_text::main::render_janitor_plan::render_janitor_plan;
use sqlbuild_core::janitor_text::main::validate_janitor_settings::validate_janitor_settings;
use sqlbuild_core::janitor_text::models::{JanitorOutcome, JanitorPlanText, JanitorRunText};
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use std::sync::Arc;
use std::time::Instant;

use sqlbuild_python_project::project_snapshot::models::WorkerBuild;

use crate::bindings::_helpers::cli::failure_cause::{FailureCause, report_failure_cause};
use crate::bindings::_helpers::cli::machine_output::report_machine_output_written;
use crate::bindings::_helpers::cli::machine_output::take_machine_output_written;
use crate::bindings::_helpers::command_runtime::preview_target::validate_preview_target;
use crate::bindings::_helpers::diff_report::support::cli_error;
use crate::bindings::_helpers::janitor::janitor_job::with_janitor_job;
use crate::bindings::_helpers::janitor::janitor_phases::JanitorCompiled;
use crate::bindings::_helpers::janitor::janitor_phases::build_janitor_execution_plan;
use crate::bindings::_helpers::janitor::janitor_phases::close_janitor_warehouse;
use crate::bindings::_helpers::janitor::janitor_phases::compile_janitor_project;
use crate::bindings::_helpers::janitor::janitor_phases::connect_janitor_warehouse;
use crate::bindings::_helpers::janitor::janitor_phases::execute_janitor_cleanup;
use crate::bindings::_helpers::janitor::janitor_phases::output_stream;
use crate::bindings::_helpers::janitor::janitor_plan::janitor_plan_text;
use crate::bindings::_helpers::janitor::janitor_plan::janitor_result_counts;
use crate::bindings::_helpers::janitor::janitor_progress::{JanitorProgressPrinter, plan_nodes};
use crate::bindings::_helpers::janitor::janitor_retention::janitor_retention;
use crate::bindings::_helpers::scenario_command::setup::stream_isatty;
use sqlbuild_python_base::presentation_text::main::stdout_supports_color::stdout_supports_color;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_driver::main::stages::discover_project_inputs::discover_project_inputs;
use sqlbuild_python_compile::compile_driver::models::DiscoveryRequest;
use sqlbuild_python_front::contracts::main::resolve_target_name::resolve_target_name;
use sqlbuild_python_planner::planner_phases::constants::DISCOVERING;
use sqlbuild_python_planner::planner_phases::main::timing::checked_step::checked_step;
use sqlbuild_python_planner::planner_warehouse::models::SyncedReads;
use sqlbuild_python_project::planner_phases::main::object::object;
use sqlbuild_state::warehouse_state::models::WarehouseState;

const COMMAND_NAME: &str = "janitor";
/// The code of a cleanup that needs a confirmation stdin cannot give.
const CONFIRMATION_CODE: &str = "C503";
const CONFIRMATION_REFUSAL: &str =
    "janitor cleanup requires confirmation, but stdin is not a terminal";
const CONFIRMATION_HELP: &str = "Run sqb janitor in a terminal to confirm, or pass --auto-approve.";
const LINE_ENDINGS: [char; 2] = ['\n', '\r'];
/// The code of a janitor that refuses to clean up a target schema holding active configured sources.
const BLOCKED_CODE: &str = "C504";

/// Why a blocked janitor cleaned up nothing, for its invocation's failure: each blocked schema and its sources.
fn blocked_cause(plan: &JanitorPlanText) -> FailureCause {
    let schemas: Vec<String> = plan
        .blocked_schemas
        .iter()
        .map(|schema| format!("{} ({})", schema.name, schema.source_names.join(", ")))
        .collect();
    FailureCause {
        error_type: "JanitorBlockedError".to_owned(),
        error_code: BLOCKED_CODE.to_owned(),
        message: format!(
            "target schemas hold active configured sources, so nothing was cleaned up: {}",
            schemas.join("; ")
        ),
        help: None,
    }
}

fn imported<'py>(py: Python<'py>, module: &str, name: &str) -> PyResult<Bound<'py, PyAny>> {
    py.import(module)?.getattr(name)
}

fn keywords<'py>(
    py: Python<'py>,
    items: &[(&str, &Bound<'py, PyAny>)],
) -> PyResult<Bound<'py, PyDict>> {
    let dict: Bound<'py, PyDict> = PyDict::new(py);
    for (name, value) in items {
        dict.set_item(*name, value)?;
    }
    Ok(dict)
}

fn settings_error(py: Python<'_>, error: JanitorSettingsError) -> PyErr {
    new_error(
        py,
        ErrorId::CliUser,
        error.message,
        (Some(error.code), None),
    )
}

fn write(stream: &Bound<'_, PyAny>, text: &str) -> PyResult<()> {
    stream.call_method1("write", (text,))?;
    stream.call_method0("flush")?;
    Ok(())
}

/// Print the `--json` document on stdout when JSON output was requested.
fn write_json(
    (request, plan): (&Bound<'_, PyAny>, Option<&JanitorPlanText>),
    outcome: JanitorOutcome,
    run: Option<&JanitorRunText>,
    error: Option<&str>,
) -> PyResult<()> {
    if !native_field(request, "json_output")?.extract::<bool>()? {
        return Ok(());
    }
    let stdout: Bound<'_, PyAny> = imported(request.py(), "sys", "stdout")?;
    write(
        &stdout,
        &format!("{}\n", format_janitor_json(plan, outcome, run, error)),
    )?;
    report_machine_output_written();
    Ok(())
}

/// Discover the project and resolve the target and output context.
fn invocation<'py>(py: Python<'py>, request: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let project_dir: Bound<'py, PyAny> = match native_field(request, "project_dir")? {
        directory if !directory.is_none() => directory,
        _ => py.import("pathlib")?.getattr("Path")?.call_method0("cwd")?,
    };
    checked_step(DISCOVERING)?;
    let discovered: Bound<'py, PyAny> = match native_field(request, "discovered_inputs")? {
        supplied if !supplied.is_none() => supplied,
        _ => discover_project_inputs(py, &DiscoveryRequest::of(&project_dir)?)?,
    };
    let as_target: Bound<'py, PyAny> = native_field(request, "as_target")?;
    validate_preview_target(
        py,
        discovered.clone(),
        as_target.extract::<Option<String>>()?,
        COMMAND_NAME.to_owned(),
    )?;
    let selected_target: Bound<'py, PyAny> = native_field(request, "selected_target")?;
    let active_target: Bound<'py, PyAny> = object(
        py,
        resolve_target_name(
            py,
            &native_field(&discovered, "project_config")?,
            &native_field(&discovered, "local_config")?,
            &selected_target,
        )?,
    )?;
    let machine_output: bool = native_field(request, "json_output")?.extract()?;
    let use_color: bool = !machine_output
        && !native_field(request, "no_color")?.extract::<bool>()?
        && stdout_supports_color(py)?;
    let options: Bound<'py, PyDict> = keywords(
        py,
        &[
            ("effective_project_dir", &project_dir),
            ("discovered_inputs", &discovered),
            ("selected_target", &selected_target),
            ("active_target_name", &active_target),
            ("as_target", &as_target),
        ],
    )?;
    options.set_item("use_color", use_color)?;
    options.set_item("machine_output", machine_output)?;
    new_record(py, RecordId::JanitorInvocation, (), Some(&options))
}

/// Effective retention settings, validated.
fn settings<'py>(
    py: Python<'py>,
    request: &Bound<'py, PyAny>,
    janitor: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let (retention_days, history_versions) = janitor_retention(
        (
            native_field(request, "retention_days")?.extract()?,
            native_field(request, "direct_state_history_versions")?.extract()?,
        ),
        janitor,
    )?;
    validate_janitor_settings(retention_days, history_versions)
        .map_err(|error| settings_error(py, error))?;
    let retention_days: Bound<'py, PyAny> = retention_days.into_pyobject(py)?.into_any();
    let history: Bound<'py, PyAny> = history_versions.into_pyobject(py)?.into_any();
    let options: Bound<'py, PyDict> = keywords(
        py,
        &[
            ("retention_days", &retention_days),
            ("direct_state_history_versions", &history),
            (
                "archive_retention_days",
                &native_field(janitor, "archive_retention_days")?,
            ),
            (
                "drop_old_name_views",
                &native_field(request, "drop_old_name_views")?,
            ),
            ("in_use_window", &native_field(janitor, "in_use_window")?),
        ],
    )?;
    options.set_item(
        "keep_in_use",
        native_field(request, "keep_in_use")?.is_truthy()?
            || native_field(janitor, "keep_in_use")?.is_truthy()?,
    )?;
    new_record(py, RecordId::JanitorSettings, (), Some(&options))
}

/// Ask for the exact confirmation phrase; an interrupt cancels, and a non-interactive stdin refuses.
fn confirmed(stream: &Bound<'_, PyAny>, plan: &JanitorPlanText) -> PyResult<bool> {
    let py: Python<'_> = stream.py();
    let stdin: Bound<'_, PyAny> = imported(py, "sys", "stdin")?;
    if stdin.is_none() || !stream_isatty(&stdin)? {
        return Err(cli_error(
            py,
            ErrorId::CliUser,
            &DiffUserError {
                message: CONFIRMATION_REFUSAL.to_owned(),
                code: CONFIRMATION_CODE.to_owned(),
                help: Some(CONFIRMATION_HELP.to_owned()),
            },
        ));
    }
    write(stream, &janitor_confirmation_prompt(plan))?;
    match stdin.call_method0("readline") {
        Ok(response) => Ok(response.extract::<String>()?.trim_end_matches(LINE_ENDINGS)
            == janitor_confirmation_phrase(plan)),
        Err(error) if error.is_instance_of::<PyKeyboardInterrupt>(py) => {
            write(stream, "\n")?;
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// Run the confirmed plan, streaming each action, then print the final line and `--json`.
fn apply(
    (request, invocation): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    (stream, style): (&Bound<'_, PyAny>, CliStyle),
    (compiled, connection): (&JanitorCompiled<'_>, &Bound<'_, PyAny>),
    (planning, plan, worker): (
        &Bound<'_, PyAny>,
        &JanitorPlanText,
        Option<&Arc<WorkerBuild>>,
    ),
) -> PyResult<i32> {
    let py: Python<'_> = stream.py();
    if let Some(worker) = worker {
        worker.planned(py, plan_nodes(plan).into_keys().collect())?;
    }
    let progress: Bound<'_, JanitorProgressPrinter> = Bound::new(
        py,
        JanitorProgressPrinter::new(stream, style, (plan.clone(), worker.cloned()))?,
    )?;
    let started: Instant = Instant::now();
    let executed: PyResult<Bound<'_, PyAny>> = execute_janitor_cleanup(
        invocation,
        (compiled, connection),
        (planning, progress.as_any()),
    );
    let elapsed_seconds: f64 = started.elapsed().as_secs_f64();
    let items = progress.get().items();
    match executed {
        Ok(result) => {
            let run: JanitorRunText = JanitorRunText {
                items,
                counts: janitor_result_counts(&result)?,
                elapsed_seconds,
            };
            write(
                stream,
                &format!(
                    "\n{}",
                    render_janitor_completion(&run.counts, Some(elapsed_seconds), false, style)
                ),
            )?;
            write_json(
                (request, Some(plan)),
                JanitorOutcome::Completed,
                Some(&run),
                None,
            )?;
            Ok(0)
        }
        Err(error) => {
            let run: JanitorRunText = JanitorRunText {
                counts: janitor_item_counts(&items),
                items,
                elapsed_seconds,
            };
            write(
                stream,
                &format!(
                    "\n{}",
                    render_janitor_completion(&run.counts, Some(elapsed_seconds), true, style)
                ),
            )?;
            let message: String = error.value(py).str()?.extract()?;
            write_json(
                (request, Some(plan)),
                JanitorOutcome::Failed,
                Some(&run),
                Some(&message),
            )?;
            Err(error)
        }
    }
}

/// Plan, preview, confirm and clean up with an open warehouse connection.
fn clean(
    request: &Bound<'_, PyAny>,
    (invocation, settings): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    (compiled, connection): (&JanitorCompiled<'_>, &Bound<'_, PyAny>),
    worker: Option<&Arc<WorkerBuild>>,
) -> PyResult<i32> {
    let style: CliStyle = CliStyle {
        use_color: native_field(invocation, "use_color")?.extract()?,
    };
    let stream: Bound<'_, PyAny> = output_stream(invocation)?;
    let planning: Bound<'_, PyAny> =
        build_janitor_execution_plan((invocation, settings), compiled, (connection, None))?;
    let plan: JanitorPlanText = janitor_plan_text(&planning)?;
    let verbose: bool = native_field(request, "verbose")?.extract()?;
    write(&stream, &render_janitor_plan(&plan, verbose, style))?;
    let blocked: i32 = i32::from(!plan.blocked_schemas.is_empty());
    if blocked != 0 {
        report_failure_cause(blocked_cause(&plan));
    }
    let as_target: Option<String> = native_field(invocation, "as_target")?.extract()?;
    if let Some(as_target) = as_target {
        let active: Option<String> = native_field(invocation, "active_target_name")?.extract()?;
        write(
            &stream,
            &janitor_preview_complete_text(&as_target, active.as_deref(), style),
        )?;
        write_json(
            (request, Some(&plan)),
            JanitorOutcome::Previewed,
            None,
            None,
        )?;
        return Ok(blocked);
    }
    if blocked != 0 {
        write_json((request, Some(&plan)), JanitorOutcome::Blocked, None, None)?;
        return Ok(1);
    }
    if !janitor_plan_has_work(&plan) {
        write(&stream, &janitor_nothing_to_do_text(style))?;
        write_json(
            (request, Some(&plan)),
            JanitorOutcome::NothingToDo,
            None,
            None,
        )?;
        return Ok(0);
    }
    if !native_field(request, "auto_approve")?.extract::<bool>()? && !confirmed(&stream, &plan)? {
        write(&stream, "Janitor cancelled.\n")?;
        write_json(
            (request, Some(&plan)),
            JanitorOutcome::Cancelled,
            None,
            None,
        )?;
        return Ok(1);
    }
    apply(
        (request, invocation),
        (&stream, style),
        (compiled, connection),
        (&planning, &plan, worker),
    )
}

/// Run one `sqb janitor` request.
#[pyfunction]
#[pyo3(signature = (*, request))]
pub(crate) fn run_janitor_command(py: Python<'_>, request: &Bound<'_, PyAny>) -> PyResult<i32> {
    run_janitor(py, &with_janitor_job(py, request)?, None)
}

/// The project's `[janitor]` settings, from the request's discovered inputs.
fn janitor_config<'py>(invocation: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    native_field(
        &native_field(invocation, "discovered_inputs")?,
        "project_config",
    )?
    .getattr("janitor")
}

/// Run one janitor request; a server run's `worker` records each action as a run node.
pub(crate) fn run_janitor(
    py: Python<'_>,
    request: &Bound<'_, PyAny>,
    worker: Option<&Arc<WorkerBuild>>,
) -> PyResult<i32> {
    let _ = take_machine_output_written();
    let invocation: Bound<'_, PyAny> = invocation(py, request)?;
    let style: CliStyle = CliStyle {
        use_color: native_field(&invocation, "use_color")?.extract()?,
    };
    let janitor: Bound<'_, PyAny> = janitor_config(&invocation)?;
    let stream: Bound<'_, PyAny> = output_stream(&invocation)?;
    if !native_field(&janitor, "enabled")?.is_truthy()? {
        write(&stream, &janitor_disabled_text(style))?;
        write_json((request, None), JanitorOutcome::Disabled, None, None)?;
        return Ok(0);
    }
    let settings: Bound<'_, PyAny> = settings(py, request, &janitor)?;
    let as_target: Option<String> = native_field(&invocation, "as_target")?.extract()?;
    if let Some(as_target) = &as_target {
        let active: Option<String> = native_field(&invocation, "active_target_name")?.extract()?;
        write(
            &stream,
            &janitor_preview_start_text(as_target, active.as_deref()),
        )?;
    }
    let compiled: JanitorCompiled<'_> = compile_janitor_project(&invocation)?;
    let connection: Bound<'_, PyAny> = connect_janitor_warehouse(&invocation, &compiled)?;
    let outcome: PyResult<i32> = clean(
        request,
        (&invocation, &settings),
        (&compiled, &connection),
        worker,
    );
    let closed: PyResult<()> = close_janitor_warehouse(&compiled, &connection);
    let code: i32 = outcome?;
    closed?;
    Ok(code)
}

/// What one janitor request would do, planned without running it: the `--json` preview of its plan, and the run node and action of everything it would clean up, none when the plan is blocked. It reads the warehouse to plan, or the `synced` copy when given, and changes nothing; its progress goes to stderr. A synced plan lists what only a run can know under `synced_copy`, and leaves out every action that depends on it.
pub(crate) fn janitor_plan_document(
    py: Python<'_>,
    request: &Bound<'_, PyAny>,
    synced: Option<Arc<WarehouseState>>,
) -> PyResult<serde_json::Value> {
    let invocation: Bound<'_, PyAny> = invocation(py, request)?;
    let janitor: Bound<'_, PyAny> = janitor_config(&invocation)?;
    if !native_field(&janitor, "enabled")?.is_truthy()? {
        return Err(new_error(
            py,
            ErrorId::CliUser,
            "the janitor is disabled for this project",
            (
                None,
                Some("Add [janitor] enabled = true to the project's settings."),
            ),
        ));
    }
    let settings: Bound<'_, PyAny> = settings(py, request, &janitor)?;
    let compiled: JanitorCompiled<'_> = compile_janitor_project(&invocation)?;
    let (plan, synced_copy): (JanitorPlanText, Option<serde_json::Value>) = match synced {
        Some(state) => {
            let reads: Arc<SyncedReads> = Arc::new(SyncedReads::new(state, false));
            let plan: JanitorPlanText = build_janitor_execution_plan(
                (&invocation, &settings),
                &compiled,
                (&py.None().into_bound(py), Some(&reads)),
            )
            .and_then(|planning| janitor_plan_text(&planning))?;
            let copy = serde_json::json!({
                "synced_at": reads.synced_at(),
                "unknown_until_run": reads.unknowns_after(&[]),
            });
            (plan, Some(copy))
        }
        None => {
            let connection: Bound<'_, PyAny> = connect_janitor_warehouse(&invocation, &compiled)?;
            let planned: PyResult<JanitorPlanText> = build_janitor_execution_plan(
                (&invocation, &settings),
                &compiled,
                (&connection, None),
            )
            .and_then(|planning| janitor_plan_text(&planning));
            let closed: PyResult<()> = close_janitor_warehouse(&compiled, &connection);
            let plan: JanitorPlanText = planned?;
            closed?;
            (plan, None)
        }
    };
    let mut document: serde_json::Value = serde_json::from_str(&format_janitor_json(
        Some(&plan),
        JanitorOutcome::Previewed,
        None,
        None,
    ))
    .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let nodes: Vec<serde_json::Value> = if plan.blocked_schemas.is_empty() {
        plan_nodes(&plan)
            .into_iter()
            .map(|(node, action)| serde_json::json!({"node": node, "action": action}))
            .collect()
    } else {
        Vec::new()
    };
    document["command"] = "janitor".into();
    document["nodes"] = nodes.into();
    if let Some(copy) = synced_copy {
        document["synced_copy"] = copy;
    }
    Ok(document)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(run_janitor_command, module)?])?;
    Ok(())
}
