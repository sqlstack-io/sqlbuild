//! The `sqb compile` command: analysis, output phases, reuse recording and printed output.

use crate::compile_driver::_helpers::stages::analysis::{AnalysisOptions, any_error};
use crate::compile_driver::main::stages::elapsed_ms::elapsed_ms;
use crate::compile_driver::main::stages::store_and_print::store_and_print;
use crate::compile_driver::models::CommandOutcome;
use crate::compile_driver::types::PhasesOutcome;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::sync::PyOnceLock;
use pyo3::types::{
    PyBool, PyDict, PyDictMethods, PyList, PyListMethods, PyMapping, PyString, PyTuple,
};
use pyo3::{IntoPyObject, pyfunction};
use sqlbuild_host::compile_context::main::collect_compile_timings::collect_compile_timings;
use sqlbuild_host::compile_context::main::timing_milliseconds::timing_milliseconds;
use sqlbuild_host::compile_context::types::CompileTimingsHandle;
use sqlbuild_python_base::native_host::models::AfterPause;
use sqlbuild_rules::custom_host_pool::constants::{
    CUSTOM_RULES_GUARD_KEY, CUSTOM_RULES_INVOCATIONS_KEY, CUSTOM_RULES_MONITOR_KEY,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use crate::compile_command::constants::WRITE_STARTED_ATTR;
use crate::compile_command::main::artifacts::failed_headers::failed_headers;
use crate::compile_command::main::artifacts::moved_failed_output::moved_failed_output;
use crate::compile_command::main::artifacts::newest_output_at_compiled::newest_output_at_compiled;
use crate::compile_command::main::artifacts::remove_failed_compile::remove_failed_compile;
use crate::compile_command::main::artifacts::undo_failed_write::undo_failed_write;
use crate::compile_command::main::invocation::compile_reuse_timings::compile_reuse_timings;
use crate::compile_command::main::invocation::format_compile_json_with_notice::format_compile_json_with_notice;
use crate::compile_command::main::invocation::format_compile_text::format_compile_text;
use crate::compile_command::main::invocation::new_artifact_recorder::new_artifact_recorder;
use crate::compile_command::models::CompileArtifactWrites;
use crate::compile_command::models::CompileReuseAttempt;
use crate::compile_command::models::CompileTextOptions;
use crate::compile_driver::_helpers::stages::analysis::analyze;
use crate::compile_driver::_helpers::stages::phases::manifest_payload;
use crate::compile_driver::_helpers::stages::phases::resolved_dag_path;
use crate::compile_driver::_helpers::stages::phases::target_dir;
use crate::compile_driver::_helpers::stages::phases::write_artifacts;
use crate::compile_driver::_helpers::stages::phases::write_dag_artifact;
use crate::rules::main::checking::format_skipped_type_proof_rules::format_skipped_type_proof_rules;
use crate::rules::main::configuration::rules_config_of::rules_config_of;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::boundary::models::Status;
use sqlbuild_python_base::build_progress::main::transient_status::status_reporter::status_reporter;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use sqlbuild_python_base::compile_context::main::input_reads::record_compile_input_reads::record_compile_input_reads;
use sqlbuild_python_base::presentation_text::main::stdout_supports_color::stdout_supports_color;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::path_posix_text::path_posix_text;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_base::records::main::registry::native_attr::native_attr;
use sqlbuild_python_base::records::types::NativeAttr;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_rules::rule_results::main::default_rules_notice::default_rules_notice;
use sqlbuild_rules::rule_results::main::format_skipped_models::format_skipped_models;

const BYPASS_OUTCOME: &str = "bypass";
/// What the JSON key of a built-in rules stage starts with.
const STAGE_KEY_PREFIX: &str = "built_in_rules.";
/// What each built-in stage's name ends with, left out of its JSON key.
const STAGE_SUFFIX: &str = " rules";

/// Compile state kept alive for process exit to reclaim, once a launcher defers teardown.
static RETAINED_UNTIL_EXIT: PyOnceLock<Py<PyList>> = PyOnceLock::new();

/// Let compiles in this process leave their project state for process exit to reclaim.
#[pyfunction]
pub(crate) fn defer_compile_teardown_to_exit(py: Python<'_>) {
    let _ = RETAINED_UNTIL_EXIT.get_or_init(py, || PyList::empty(py).unbind());
}

/// Keep `value` alive until the process exits when teardown is deferred.
fn retain_until_exit(value: &Bound<'_, PyAny>) -> PyResult<()> {
    match RETAINED_UNTIL_EXIT.get(value.py()) {
        Some(retained) => retained.bind(value.py()).append(value),
        None => Ok(()),
    }
}

/// The per-invocation recorders a compile runs inside.
struct Recorders<'py> {
    detailed_timings: CompileTimingsHandle,
    input_reads: Bound<'py, PyAny>,
    artifact_writes: Py<CompileArtifactWrites>,
    prepared_artifacts: Bound<'py, PyAny>,
}

/// Run `body` with Python's garbage collector paused, then freeze it when the process exits soon after, as a one-shot command's does, or else resume it.
pub(crate) fn collecting_later<T>(py: Python<'_>, body: impl FnOnce() -> T) -> PyResult<T> {
    let after: AfterPause = if RETAINED_UNTIL_EXIT.get(py).is_some() {
        AfterPause::Freeze
    } else {
        AfterPause::Resume
    };
    after.paused(py, body)
}

/// `CompileReuseAttempt` of a compile that did not consult the reuse record.
pub(crate) fn bypass_attempt<'py>(
    py: Python<'py>,
    request: &Bound<'py, PyAny>,
    started: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let path_class: Bound<'py, PyAny> = imported(py, "pathlib", "Path")?;
    let project_dir: Bound<'py, PyAny> = native_field(request, "project_dir")?;
    let project_dir: Bound<'py, PyAny> = if project_dir.is_truthy()? {
        project_dir
    } else {
        path_class.call_method0("cwd")?
    };
    call_with(
        py.get_type::<CompileReuseAttempt>().as_any(),
        &[
            ("outcome", BYPASS_OUTCOME.into_pyobject(py)?.into_any()),
            ("project_dir", path_class.call1((project_dir,))?),
            ("started", started.into_pyobject(py)?.into_any()),
        ],
    )
}

/// The phase status: a spinner on a terminal and phase lines elsewhere, none with `--json`.
pub(crate) fn compile_status<'py>(request: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = request.py();
    if native_field(request, "json_output")?.is_truthy()? {
        return Ok(py.None().into_bound(py));
    }
    let stdout: Bound<'py, PyAny> = py.import("sys")?.getattr("stdout")?;
    let use_color: bool =
        !native_field(request, "no_color")?.is_truthy()? && stdout_supports_color(py)?;
    status_reporter(&stdout, use_color)
}

/// Close the status line when one is shown.
fn close_status(status: &Status<'_>) -> PyResult<()> {
    if !status.0.is_none() {
        status.0.call_method0("close")?;
    }
    Ok(())
}

/// Compile inside the recorders, then store the reusable compile and print its output.
pub(crate) fn recorded_compile<'py>(
    (request, attempt): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (output, status): (&Bound<'py, PyAny>, &Status<'py>),
    total_start: f64,
) -> PyResult<i64> {
    let phases: PyResult<PhasesOutcome<'py>> =
        compile_phases((request, attempt), (output, status), total_start);
    close_status(status)?;
    let phases: PhasesOutcome<'py> = phases?;
    crate::compile_delta::main::verify::full_compile_finished::full_compile_finished(
        output,
        (phases.0.exit_code, phases.0.artifacts_written),
        &phases.2,
    )?;
    store_and_print((request, attempt), output, phases)
}

/// Run the compile's phases inside its recorders, without storing or printing it.
pub(crate) fn compile_phases<'py>(
    (request, attempt): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (output, status): (&Bound<'py, PyAny>, &Status<'py>),
    total_start: f64,
) -> PyResult<PhasesOutcome<'py>> {
    let py: Python<'py> = request.py();
    let skip_write: bool =
        native_field(&native_field(request, "profile_flags")?, "skip_write")?.is_truthy()?;
    let staging: bool = !skip_write
        && sqlbuild_python_base::compile_context::main::delta::injection::injection().is_none();
    let (outcome, input_reads, artifact_writes): (
        CommandOutcome,
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
    ) = collect_compile_timings(|detailed_timings| {
        within(
            &Bound::new(py, record_compile_input_reads())?.into_any(),
            |input_reads| {
                let artifact_writes: Py<CompileArtifactWrites> = new_artifact_recorder(py)?;
                let manager: Bound<'py, PyAny> = call_with(
                    &native_attr(py, NativeAttr::PreparedCompileArtifacts)?,
                    &[
                        ("enabled", PyBool::new(py, staging).to_owned().into_any()),
                        (
                            "artifact_writes",
                            artifact_writes.bind(py).clone().into_any(),
                        ),
                    ],
                )?;
                retain_until_exit(&manager)?;
                within(&manager, |prepared_artifacts| {
                    let recorders: Recorders<'py> = Recorders {
                        detailed_timings: Rc::clone(detailed_timings),
                        input_reads: input_reads.clone(),
                        artifact_writes: artifact_writes.clone_ref(py),
                        prepared_artifacts: prepared_artifacts.clone(),
                    };
                    let reuse_timings: Bound<'py, PyAny> =
                        compile_reuse_timings(attempt)?.into_any();
                    let outcome: CommandOutcome = compiled_with_status(
                        (request, &recorders),
                        (status, output),
                        (total_start, &reuse_timings),
                    )?;
                    Ok((
                        outcome,
                        recorders.input_reads,
                        recorders.artifact_writes.into_bound(py).into_any(),
                    ))
                })
            },
        )
    })?;
    Ok((outcome, input_reads, artifact_writes))
}

/// `_run_compile_with_status`: analyze, run the output phases and record the command output.
fn compiled_with_status<'py>(
    (request, recorders): (&Bound<'py, PyAny>, &Recorders<'py>),
    (status, output): (&Status<'py>, &Bound<'py, PyAny>),
    (total_start, reuse_timings): (f64, &Bound<'py, PyAny>),
) -> PyResult<CommandOutcome> {
    let py: Python<'py> = request.py();
    let project_dir: Bound<'py, PyAny> = native_field(request, "project_dir")?;
    let project_dir: Bound<'py, PyAny> = if project_dir.is_none() {
        imported(py, "pathlib", "Path")?.call_method0("cwd")?
    } else {
        project_dir
    };
    let prepared_artifacts: &Bound<'py, PyAny> = &recorders.prepared_artifacts;
    call_with(
        &native_field(prepared_artifacts, "remove_abandoned_staging")?,
        &[("target_dir", target_dir(&project_dir)?)],
    )?;
    let analysis: Bound<'py, PyAny> =
        analyze(analysis_options(request, &project_dir, recorders, status)?)?;
    retain_until_exit(&analysis)?;
    let analysis_failed: bool = any_error(&native_field(&analysis, "diagnostics")?)?;
    let project: Bound<'py, PyAny> = native_field(&native_field(&analysis, "graph")?, "project")?;
    let target: PathBuf = target_dir(&project_dir)?.extract()?;
    let delta_model_paths: Option<Vec<String>> =
        injection().map(|injection| injection.project_model_paths.clone());
    let skip_write: bool =
        native_field(&native_field(request, "profile_flags")?, "skip_write")?.is_truthy()?;
    let manifest_requested: bool = native_field(request, "manifest")?.is_truthy()?;
    let manifest: Bound<'py, PyAny> = manifest_payload(manifest_requested, &analysis, status)?;
    let dag_path: Bound<'py, PyAny> = if analysis_failed {
        py.None().into_bound(py)
    } else {
        native_field(request, "dag_path")?
    };
    let recorder: Option<&Py<CompileArtifactWrites>> = Some(&recorders.artifact_writes);
    let headers: Option<HashMap<String, String>> = if analysis_failed {
        Some(failed_headers(
            &native_field(&analysis, "diagnostics")?,
            &project_dir,
        )?)
    } else {
        None
    };
    let write_output = || -> PyResult<(Bound<'py, PyAny>, i64)> {
        if !skip_write {
            newest_output_at_compiled(&target, analysis_failed, delta_model_paths.is_some(), py)?;
        }
        write_dag_artifact((&dag_path, &project_dir), (&analysis, recorder), status)?;
        let (written, write_ms): (Bound<'py, PyAny>, i64) = write_artifacts(
            (skip_write, headers.as_ref(), &project_dir),
            (&analysis, &manifest),
            (prepared_artifacts, recorder),
            status,
        )?;
        let written: Bound<'py, PyAny> = if skip_write {
            written
        } else if let Some(headers) = &headers {
            let failing: Vec<String> = moved_failed_output(
                &target,
                (
                    &match &delta_model_paths {
                        Some(paths) => paths.clone(),
                        None => model_paths(&project)?,
                    },
                    headers,
                ),
                recorder,
                py,
            )?;
            replaced(
                &written,
                &[
                    (
                        "failed_compile",
                        PyBool::new(py, true).to_owned().into_any(),
                    ),
                    ("failed_model_sql", PyTuple::new(py, failing)?.into_any()),
                ],
            )?
        } else {
            remove_failed_compile(&target)?;
            written
        };
        Ok((written, write_ms))
    };
    let (written, write_ms): (Bound<'py, PyAny>, i64) = match write_output() {
        Ok(output) => output,
        Err(error) => {
            let _ = undo_failed_write(&target, py);
            let _ = error.value(py).setattr(WRITE_STARTED_ATTR, true);
            return Err(error);
        }
    };
    let timings: Bound<'py, PyDict> = timings_ms(
        (&analysis, write_ms),
        (&recorders.detailed_timings, reuse_timings),
        total_start,
    )?;
    let diagnostics: Bound<'py, PyTuple> = PyTuple::new(
        py,
        native_field(&analysis, "diagnostics")?
            .try_iter()?
            .chain(native_field(&written, "diagnostics")?.try_iter()?)
            .collect::<PyResult<Vec<_>>>()?,
    )?;
    crate::compile_delta::main::report_hooks::record_compile_facts::record_compile_facts(
        &native_field(&analysis, "graph")?,
        &diagnostics,
    )?;
    crate::compile_command::main::invocation::settle_full_compile::settle_full_compile(py)?;
    let mut exit_code: i64 = 0;
    for diagnostic in diagnostics.as_any().try_iter()? {
        if native_field(&diagnostic?, "is_error")?.is_truthy()? {
            exit_code = 1;
            break;
        }
    }
    close_status(status)?;
    let skipped_notes = [
        format_skipped_type_proof_rules(
            native_field(&analysis, "skipped_type_proof_rules")?.extract()?,
        ),
        format_skipped_models(
            &native_field(&analysis, "skipped_models")?.extract::<Vec<_>>()?,
            false,
        ),
    ];
    for skipped_note in skipped_notes.into_iter().flatten() {
        output.call_method1("print_stderr_line", (format!("note: {skipped_note}"),))?;
    }
    let dag_artifact_path: Option<PathBuf> =
        if analysis_failed || native_field(request, "dag_path")?.is_none() {
            None
        } else {
            Some(resolved_dag_path(&project_dir, &native_field(request, "dag_path")?)?.extract()?)
        };
    let outcome: CommandOutcome = CommandOutcome {
        exit_code,
        compile_cache_enabled: !native_field(&analysis, "graph")?
            .getattr("project")?
            .getattr("compile_cache_dir")?
            .is_none(),
        artifacts_written: !(analysis_failed || skip_write),
        dag_artifact_path,
    };
    record_output(
        (request, &analysis),
        (&written, &diagnostics, &timings),
        output,
    )?;
    Ok(outcome)
}

/// The keyword options of the analysis phase.
fn analysis_options<'py>(
    request: &Bound<'py, PyAny>,
    project_dir: &Bound<'py, PyAny>,
    recorders: &Recorders<'py>,
    status: &Status<'py>,
) -> PyResult<AnalysisOptions<'py>> {
    let py: Python<'py> = request.py();
    let selection: Bound<'py, PyAny> = new_record_with(
        py,
        RecordId::CompileAnalysisSelection,
        &[
            ("select", native_field(request, "select")?),
            ("exclude", native_field(request, "exclude")?),
            ("no_cache", native_field(request, "no_cache")?),
        ],
    )?;
    Ok(AnalysisOptions {
        project_dir: project_dir.clone(),
        no_sql_validation: native_field(request, "no_sql_validation")?,
        selected_target: native_field(request, "selected_target")?,
        lineage_mode: native_field(request, "lineage_mode")?,
        cli_vars: native_field(request, "cli_vars")?,
        profile_flags: native_field(request, "profile_flags")?,
        analysis_selection: selection,
        include_node_identities: std::env::var_os(crate::frontier::constants::CAPTURE_DIR_ENV_VAR)
            .is_some_and(|directory| !directory.is_empty()),
        status: status.0.clone(),
        prepared_artifacts: recorders.prepared_artifacts.clone(),
        verbose: native_field(request, "verbose")?.is_truthy()?,
    })
}

/// The project-relative path of each model `project` compiled.
fn model_paths(project: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    native_field(project, "models")?
        .try_iter()?
        .map(|model| path_posix_text(&native_field(&model?, "relative_path")?))
        .collect()
}

/// `built_in_rules.per_model_ms` for the stage `per-model rules`.
fn stage_timing_key(stage: &str) -> String {
    let slug: String = stage
        .trim_end_matches(STAGE_SUFFIX)
        .to_lowercase()
        .replace([' ', '-'], "_");
    format!("{STAGE_KEY_PREFIX}{slug}_ms")
}

/// The compile's phase timings, in the order `--json` reports them.
fn timings_ms<'py>(
    (analysis, write_ms): (&Bound<'py, PyAny>, i64),
    (detailed_timings, reuse_timings): (&CompileTimingsHandle, &Bound<'py, PyAny>),
    total_start: f64,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = analysis.py();
    let timings: Bound<'py, PyDict> = PyDict::new(py);
    for (key, attribute) in [
        ("discover_ms", "discover_ms"),
        ("graph_ms", "graph_ms"),
        ("lineage_ms", "lineage_ms"),
        ("contracts_ms", "contract_ms"),
        ("contracts_cpu_ms", "contract_cpu_ms"),
        ("built_in_rules_ms", "built_in_rules_ms"),
        ("custom_rules_ms", "custom_rules_ms"),
        ("custom_rules_cpu_ms", "custom_rules_cpu_ms"),
        ("early_lint_wait_ms", "early_lint_wait_ms"),
        ("rule_cache_hits", "rule_cache_hits"),
        ("rule_cache_misses", "rule_cache_misses"),
    ] {
        timings.set_item(key, native_field(analysis, attribute)?)?;
    }
    for key in [
        CUSTOM_RULES_INVOCATIONS_KEY,
        CUSTOM_RULES_MONITOR_KEY,
        CUSTOM_RULES_GUARD_KEY,
    ] {
        timings.set_item(key, 0)?;
    }
    for entry in native_field(analysis, "custom_rule_timings")?.try_iter()? {
        let (key, value): (String, u64) = entry?.extract()?;
        timings.set_item(key, value)?;
    }
    for entry in native_field(analysis, "built_in_rule_stages")?.try_iter()? {
        let (stage, value): (String, u64) = entry?.extract()?;
        timings.set_item(stage_timing_key(&stage), value)?;
    }
    timings.set_item("write_ms", write_ms)?;
    for (key, value) in timing_milliseconds(detailed_timings) {
        timings.set_item(key, value)?;
    }
    timings.update(reuse_timings.cast::<PyMapping>()?)?;
    timings.set_item("total_ms", elapsed_ms(py, total_start)?)?;
    Ok(timings)
}

/// Record the command's text or JSON output, with the semantic coverage notice for JSON.
fn record_output<'py>(
    (request, analysis): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (written, diagnostics, timings): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyTuple>,
        &Bound<'py, PyDict>,
    ),
    output: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let py: Python<'py> = request.py();
    let graph: Bound<'py, PyAny> = native_field(analysis, "graph")?;
    let selected_keys: Bound<'py, PyAny> = native_field(analysis, "selected_keys")?;
    let validation_enabled: Bound<'py, PyAny> = PyBool::new(
        py,
        !native_field(request, "no_sql_validation")?.is_truthy()?,
    )
    .to_owned()
    .into_any();
    let shared: [(&str, Bound<'py, PyAny>); 7] = [
        ("graph", graph.clone()),
        ("written", written.clone()),
        ("manifest", native_field(request, "manifest")?),
        ("lineage", native_field(analysis, "lineage")?),
        ("lineage_mode", native_field(request, "lineage_mode")?),
        ("diagnostics", diagnostics.clone().into_any()),
        ("selected_keys", selected_keys.clone()),
    ];
    let mut arguments: Vec<(&str, Bound<'py, PyAny>)> = shared.to_vec();
    let rendered: Bound<'py, PyString> = if native_field(request, "json_output")?.is_truthy()? {
        arguments.push(("timings_ms", timings.clone().into_any()));
        arguments.push(("sql_validation_enabled", validation_enabled));
        let print_notice = |notice: Bound<'py, PyString>| -> PyResult<()> {
            output.call_method1("print_stderr_line", (notice,))?;
            Ok(())
        };
        PyString::new(
            py,
            &format_compile_json_with_notice(py, Some(keywords(py, &arguments)?), print_notice)?,
        )
    } else {
        let use_color: bool =
            !native_field(request, "no_color")?.is_truthy()? && stdout_supports_color(py)?;
        let project_dir: PathBuf = native_field(request, "project_dir")?.extract()?;
        let select_omitted: bool =
            matches!(rules_config_of(&project_dir)?, Ok(config) if config.select.is_none());
        let codes: Vec<String> = diagnostics
            .try_iter()?
            .map(|diagnostic| native_field(&diagnostic?, "code")?.extract::<Option<String>>())
            .filter_map(Result::transpose)
            .collect::<PyResult<_>>()?;
        format_compile_text(
            (&graph, written, &native_field(analysis, "lineage")?),
            (
                diagnostics.as_any(),
                &selected_keys,
                &native_field(request, "lineage_mode")?,
            ),
            (
                native_field(request, "manifest")?.is_truthy()?,
                validation_enabled.is_truthy()?,
            ),
            &CompileTextOptions {
                use_color,
                default_rules_notice: default_rules_notice(
                    select_omitted,
                    codes.iter().map(String::as_str),
                ),
                verbose: native_field(request, "verbose")?.is_truthy()?,
            },
        )?
    };
    output.call_method1("record_stdout", (rendered,))?;
    Ok(())
}
