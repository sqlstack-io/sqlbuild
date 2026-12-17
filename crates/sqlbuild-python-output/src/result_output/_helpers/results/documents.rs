//! Execution-result JSON documents for build, seed, load, clone, test, audit and scenario commands.

use crate::result_output::main::results::audit_execution_json::audit_execution_json;
use crate::result_output::main::results::audit_projection::audit_projection;
use crate::result_output::main::results::test_execution_json::test_execution_json;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyDictMethods, PyList, PyTuple};
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_host::models::{
    AuditExecutionResult, BuildExecutionResult, BuildStatus, ExecutionStatus,
    ScenarioLocalRunStatus, ScenarioRunResult, SqlTestExecutionResult,
};
use sqlbuild_python_base::python_entry;

use crate::build_progress::models::BuildResultRefs;
use crate::result_output::_helpers::results::aggregation::RetainedBuildResults;
use crate::result_output::_helpers::results::assets::function_assets;
use crate::result_output::_helpers::results::assets::load_assets;
use crate::result_output::_helpers::results::assets::model_assets;
use crate::result_output::_helpers::results::assets::python_node_assets;
use crate::result_output::_helpers::results::assets::seed_assets;
use crate::result_output::_helpers::results::assets::without_none;
use crate::result_output::_helpers::results::checks::audit_checks;
use crate::result_output::_helpers::results::checks::python_checks;
use crate::result_output::_helpers::results::checks::scenario_check;
use crate::result_output::_helpers::results::checks::scenario_result;
use crate::result_output::_helpers::results::checks::sql_test_checks;
use crate::result_output::_helpers::results::projection::Projection;
use crate::result_output::_helpers::results::projection::rounded;
use crate::result_output::main::results::format_build_execution_json::format_build_execution_json;
use crate::result_output::models::BuildJsonOptions;
use sqlbuild_core::build_progress::main::unreconciled_retention_warning::unreconciled_retention_warning;
use sqlbuild_core::build_progress::main::unrecorded_fingerprints_warning::unrecorded_fingerprints_warning;
use sqlbuild_core::build_progress::models::{BuildResultCounts, StatusCounts};
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::compile_outputs::main::indented_json::indented_json;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::types::ReadResult;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_planner::plan_output::main::any::any;
use sqlbuild_python_planner::plan_output::main::dict::dict;
use sqlbuild_python_planner::plan_output::main::text::text;

const JSON_VERSION: i64 = 1;
pub(crate) const FAILED: &str = "failed";
const SUCCESS: &str = "success";
pub(crate) const BUILD_OPTIONS: (&[&str], &[&str]) = (
    &["result", "plan"],
    &[
        "python_node_results",
        "python_check_results",
        "command",
        "run_id",
        "cost",
    ],
);
const DEGRADABLE_BUILD_OPTIONS: (&[&str], &[&str]) = (
    &["result", "plan", "execution_succeeded"],
    &[
        "python_node_results",
        "python_check_results",
        "command",
        "run_id",
        "cost",
    ],
);
pub(crate) const TYPED_BUILD_OPTIONS: (&[&str], &[&str]) =
    (&["plan", "execution_succeeded"], BUILD_OPTIONS.1);
pub(crate) const SCENARIO_OPTIONS: (&[&str], &[&str]) = (
    &["results"],
    &["local", "run_namespace", "namespace_source", "duration_ms"],
);
/// The optional sections of a document after `checks`.
#[derive(Default)]
pub(crate) struct Extras<'py> {
    pub(crate) scenarios: Vec<Bound<'py, PyDict>>,
    pub(crate) run_id: Option<Bound<'py, PyAny>>,
    pub(crate) cost: Option<Bound<'py, PyAny>>,
    pub(crate) execution: Option<Bound<'py, PyDict>>,
    /// Entries appended after every other section.
    pub(crate) trailing: Vec<(&'static str, Bound<'py, PyAny>)>,
}

/// The document body shared by every command.
pub(crate) struct Document<'py> {
    pub(crate) command: String,
    pub(crate) status: String,
    pub(crate) summary: Bound<'py, PyDict>,
    pub(crate) assets: Vec<Bound<'py, PyDict>>,
    pub(crate) checks: Vec<Bound<'py, PyDict>>,
}

/// `json.dumps(payload, indent=2) + "\n"`, failed when the lifecycle terminal failed.
pub(crate) fn emitted<'py>(
    projection: &Projection<'py>,
    document: Document<'py>,
    extras: Extras<'py>,
) -> PyResult<String> {
    let py: Python<'py> = document.summary.py();
    let mut status: String = document.status;
    if let Some(terminal) = projection.lifecycle_terminal()?
        && text(&native_field(&terminal, "event_type")?)?.ends_with(FAILED)
    {
        status = FAILED.to_owned();
    }
    let payload: Bound<'py, PyDict> = dict(
        py,
        vec![
            ("version", any(py, JSON_VERSION)?),
            ("command", any(py, document.command)?),
            ("status", any(py, status)?),
            ("summary", document.summary.into_any()),
            ("assets", PyTuple::new(py, document.assets)?.into_any()),
            ("checks", PyTuple::new(py, document.checks)?.into_any()),
        ],
    )?;
    if !extras.scenarios.is_empty() {
        payload.set_item("scenarios", PyTuple::new(py, extras.scenarios)?)?;
    }
    if let Some(run_id) = extras.run_id.filter(|run_id| !run_id.is_none()) {
        payload.set_item("run_id", run_id)?;
    }
    if let Some(cost) = extras.cost.filter(|cost| !cost.is_none()) {
        payload.set_item("cost", cost)?;
    }
    if let Some(execution) = extras.execution {
        payload.set_item("execution", execution)?;
    }
    for (key, value) in extras.trailing {
        payload.set_item(key, value)?;
    }
    Ok(indented_json(payload.as_any())? + "\n")
}

pub(crate) fn count_status(
    results: &[Bound<'_, PyAny>],
    field: &str,
    status: &str,
) -> PyResult<usize> {
    let mut count: usize = 0;
    for result in results {
        if native_field(&native_field(result, field)?, "value")?.eq(status)? {
            count += 1;
        }
    }
    Ok(count)
}

fn count_truthy(results: &[Bound<'_, PyAny>], field: &str) -> PyResult<usize> {
    let mut count: usize = 0;
    for result in results {
        if native_field(result, field)?.is_truthy()? {
            count += 1;
        }
    }
    Ok(count)
}

pub(crate) fn summary<'py>(
    py: Python<'py>,
    entries: &[(&str, usize)],
) -> PyResult<Bound<'py, PyDict>> {
    dict(
        py,
        entries
            .iter()
            .map(|(key, count)| Ok((*key, any(py, *count)?)))
            .collect::<PyResult<_>>()?,
    )
}

/// One group of the build summary, with the same keys for nodes, tests and audits.
fn status_summary<'py>(py: Python<'py>, counts: &StatusCounts) -> PyResult<Bound<'py, PyDict>> {
    dict(
        py,
        [
            ("pass_count", counts.pass),
            ("warn_count", counts.warn),
            ("fail_count", counts.fail),
            ("timeout_count", counts.timeout),
            ("skip_count", counts.skip),
            ("ignored_count", counts.ignored),
            ("insufficient_count", counts.insufficient),
            ("not_run_count", counts.not_run),
            ("total_count", counts.total()),
        ]
        .into_iter()
        .map(|(key, value)| Ok((key, any(py, value)?)))
        .collect::<PyResult<_>>()?,
    )
}

fn count_i64(value: usize) -> PyResult<i64> {
    i64::try_from(value)
        .map_err(|_| pyo3::exceptions::PyOverflowError::new_err("count does not fit in i64"))
}

pub(crate) fn outcome_status(fail_count: usize) -> String {
    if fail_count == 0 { SUCCESS } else { FAILED }.to_owned()
}

/// The argument when it was passed and is not `None`.
pub(crate) fn passed<'py>(
    arguments: &KeywordArguments<'py>,
    name: &str,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let value: Bound<'py, PyAny> = arguments.value(name)?;
    Ok((!value.is_none()).then_some(value))
}

/// What the build JSON document renders beside the executor result: the plan, the Python node and check results, and the run ID and cost.
pub(crate) type BuildJsonInputs<'py> = (
    Bound<'py, PyAny>,
    (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>),
    (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>),
);

/// The build JSON options and inputs a keyword entry was passed; absent and `None` values read as not given.
pub(crate) fn read_build_json<'py>(
    arguments: &KeywordArguments<'py>,
) -> PyResult<(BuildJsonOptions, BuildJsonInputs<'py>)> {
    Ok((
        BuildJsonOptions {
            command: if arguments.passed("command")? {
                Some(arguments.value("command")?.extract()?)
            } else {
                None
            },
            execution_succeeded: arguments.flag("execution_succeeded")?,
        },
        (
            arguments.value("plan")?,
            (
                passed(arguments, "python_node_results")?,
                passed(arguments, "python_check_results")?,
            ),
            (passed(arguments, "run_id")?, passed(arguments, "cost")?),
        ),
    ))
}

/// The command name of `options`, `build` when not given.
fn command_name(options: &BuildJsonOptions) -> String {
    options
        .command
        .clone()
        .unwrap_or_else(|| "build".to_owned())
}

/// A sequence argument that defaults to empty.
fn sequence<'py>(py: Python<'py>, value: Option<Bound<'py, PyAny>>) -> Bound<'py, PyAny> {
    value.unwrap_or_else(|| PyTuple::empty(py).into_any())
}

/// The build document with its audit-history projection, or a minimal degraded document.
#[python_entry("format_degradable_build_execution_json", keywords = DEGRADABLE_BUILD_OPTIONS)]
fn format_degradable_build_execution_json(arguments: KeywordArguments<'_>) -> PyResult<String> {
    degradable_build_json(
        &arguments,
        &BuildExecutionResult::read(&arguments.value("result")?)?,
    )
}

/// The build document for `result` and the `arguments` options, or a minimal degraded one.
pub(crate) fn degradable_build_json<'py>(
    arguments: &KeywordArguments<'py>,
    result: &BuildExecutionResult<Bound<'py, PyAny>>,
) -> PyResult<String> {
    let (options, inputs) = &read_build_json(arguments)?;
    let py: Python<'py> = inputs.0.py();
    let execution_succeeded: bool = options.execution_succeeded;
    let rendered: PyResult<String> = audit_projection(
        py,
        (
            result.audit_result_projection_attempted_count,
            result.audit_result_projection_written_count,
            result.audit_result_projection_failed_count,
        ),
    )
    .and_then(|trailing| build_json(options, inputs, result, trailing));
    let error: pyo3::PyErr = match rendered {
        Ok(payload) => return Ok(payload),
        Err(error) => error,
    };
    let degradable: bool = error.is_instance_of::<pyo3::exceptions::PyTypeError>(py)
        || error.is_instance_of::<pyo3::exceptions::PyValueError>(py)
        || error.is_instance(
            py,
            &host_entry(py, ExecutorHost::ObservabilityValidationError)?,
        );
    if !degradable {
        return Err(error);
    }
    let command: String = command_name(options);
    degraded_document(
        py,
        (command, if execution_succeeded { SUCCESS } else { FAILED }),
        error.value(py).as_any(),
        execution_succeeded,
    )
}

pub(crate) fn build_json<'py>(
    options: &BuildJsonOptions,
    (plan, (python_node_results, python_check_results), (run_id, cost)): &BuildJsonInputs<'py>,
    result: &BuildExecutionResult<Bound<'py, PyAny>>,
    trailing: Vec<(&'static str, Bound<'py, PyAny>)>,
) -> PyResult<String> {
    let py: Python<'py> = plan.py();
    let command: String = command_name(options);
    let projection: Projection<'py> = Projection::installed(py)?;
    let python_node_results: Bound<'py, PyAny> = sequence(py, python_node_results.clone());
    let python_check_results: Bound<'py, PyAny> = sequence(py, python_check_results.clone());
    let retained = RetainedBuildResults::new(result, &projection)?;
    let nodes: Vec<Bound<'py, PyAny>> = projection.terminal_results(&python_node_results)?;
    let checks_run: Vec<Bound<'py, PyAny>> = projection.terminal_results(&python_check_results)?;
    let python_fail: usize = count_status(&nodes, "status", FAILED)?;
    let check_fail: usize = count_truthy(&checks_run, "failed")?;
    let check_warn: usize = count_truthy(&checks_run, "warned")?;
    let check_pass: usize = count_truthy(&checks_run, "passed")?;
    let check_skip: usize = count_truthy(&checks_run, "skip_mode")?;
    let status: String =
        if result.status == BuildStatus::Failed || python_fail > 0 || check_fail > 0 {
            FAILED.to_owned()
        } else {
            SUCCESS.to_owned()
        };
    let mut checks: Vec<Bound<'py, PyDict>> = sql_test_checks(&projection, &retained.tests)?;
    for audits in [&retained.source_audits, &retained.end_audits] {
        checks.extend(audit_checks(&projection, audits, false)?);
    }
    for model in &retained.models {
        checks.extend(audit_checks(
            &projection,
            &model.audit_results.iter().collect::<Vec<_>>(),
            projection.terminal_recorded(model)?,
        )?);
    }
    checks.extend(python_checks(&projection, &checks_run)?);
    let mut assets: Vec<Bound<'py, PyDict>> =
        model_assets(&projection, &retained.models, Some(&plan))?;
    assets.extend(seed_assets(&projection, &retained.seeds, Some(&plan))?);
    assets.extend(function_assets(
        &projection,
        &retained.functions,
        Some(&plan),
    )?);
    assets.extend(load_assets(&projection, &retained.loads)?);
    assets.extend(python_node_assets(&projection, &nodes)?);
    let unrecorded_fingerprints: Option<(&str, String)> = unrecorded_fingerprints_warning(
        result.unrecorded_fingerprint_count,
        result.unrecorded_fingerprint_error.as_deref(),
    );
    let unreconciled_retention: Option<(&str, String)> =
        unreconciled_retention_warning(result.unreconciled_retention_error.as_deref());
    let mut warnings: Vec<Bound<'py, PyDict>> = Vec::new();
    if let Some((code, message)) = &unrecorded_fingerprints {
        warnings.push(dict(
            py,
            vec![
                ("code", any(py, *code)?),
                ("model_count", any(py, result.unrecorded_fingerprint_count)?),
                ("message", any(py, message.as_str())?),
            ],
        )?);
    }
    if let Some((code, message)) = &unreconciled_retention {
        warnings.push(dict(
            py,
            vec![
                ("code", any(py, *code)?),
                ("message", any(py, message.as_str())?),
            ],
        )?);
    }
    let mut trailing = trailing;
    if !warnings.is_empty() {
        trailing.push(("warnings", PyList::new(py, warnings)?.into_any()));
    }
    let mut counts: BuildResultCounts = BuildResultRefs {
        failed: result.status == BuildStatus::Failed,
        warning_count: result.warning_count,
        unrecorded_fingerprints: unrecorded_fingerprints.map(|(_, message)| message),
        unreconciled_retention: unreconciled_retention.map(|(_, message)| message),
        models: retained.models,
        seeds: retained.seeds,
        functions: retained.functions,
        loads: retained.loads,
        tests: retained.tests,
        source_audits: retained.source_audits,
        end_audits: retained.end_audits,
    }
    .counts(py, &nodes)?;
    counts.nodes.pass += count_i64(check_pass)?;
    counts.nodes.warn += count_i64(check_warn)?;
    counts.nodes.fail += count_i64(check_fail)?;
    counts.nodes.skip += count_i64(check_skip)?;
    let summary: Bound<'py, PyDict> = dict(
        py,
        vec![
            ("nodes", status_summary(py, &counts.nodes)?.into_any()),
            ("tests", status_summary(py, &counts.tests)?.into_any()),
            ("audits", status_summary(py, &counts.audits)?.into_any()),
        ],
    )?;
    emitted(
        &projection,
        Document {
            command,
            status,
            summary,
            assets,
            checks,
        },
        Extras {
            run_id: run_id.clone(),
            cost: cost.clone(),
            trailing,
            ..Extras::default()
        },
    )
}

/// Format test command execution results as JSON.
#[python_entry]
#[pyfunction]
#[pyo3(signature = (*, results))]
pub(crate) fn format_test_execution_json<'py>(
    py: Python<'py>,
    results: Bound<'py, PyAny>,
) -> PyResult<String> {
    let all = Vec::<SqlTestExecutionResult<_>>::read(&results)?;
    test_execution_json(py, &all)
}

/// Format audit command execution results as JSON.
#[python_entry]
#[pyfunction]
#[pyo3(signature = (*, results, configured_concurrency = None, worker_count = None))]
pub(crate) fn format_audit_execution_json<'py>(
    py: Python<'py>,
    results: Bound<'py, PyAny>,
    configured_concurrency: Option<Bound<'py, PyAny>>,
    worker_count: Option<Bound<'py, PyAny>>,
) -> PyResult<String> {
    let all = Vec::<AuditExecutionResult<_>>::read(&results)?;
    audit_execution_json(py, &all, (configured_concurrency, worker_count), Vec::new())
}

pub(crate) fn namespace_execution<'py>(
    py: Python<'py>,
    run_namespace: Option<Bound<'py, PyAny>>,
    namespace_source: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    dict(
        py,
        vec![
            (
                "scenario_namespace",
                run_namespace.unwrap_or_else(|| py.None().into_bound(py)),
            ),
            ("scenario_namespace_source", namespace_source),
        ],
    )
}

fn scenario_failed(result: &ScenarioRunResult<Bound<'_, PyAny>>, local: bool) -> bool {
    if !local {
        return result.status == ExecutionStatus::Failed;
    }
    matches!(
        result.local_status,
        Some(ScenarioLocalRunStatus::Fail | ScenarioLocalRunStatus::Error)
    )
}

/// Format scenario test command execution results as JSON.
#[python_entry]
#[pyfunction]
#[pyo3(signature = (**options))]
pub(crate) fn format_scenario_execution_json<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<String> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "format_scenario_execution_json",
        options,
        SCENARIO_OPTIONS,
    )?;
    let results = Vec::<ScenarioRunResult<_>>::read(&arguments.value("results")?)?;
    scenario_json(py, &arguments, &results)
}

pub(crate) fn scenario_json<'py>(
    py: Python<'py>,
    arguments: &KeywordArguments<'py>,
    results: &[ScenarioRunResult<Bound<'py, PyAny>>],
) -> PyResult<String> {
    let local: bool = arguments.passed("local")? && arguments.flag("local")?;
    let run_namespace: Option<Bound<'py, PyAny>> = passed(arguments, "run_namespace")?;
    let namespace_source: Option<Bound<'py, PyAny>> = passed(arguments, "namespace_source")?;
    let duration_ms: Option<f64> = arguments.value("duration_ms")?.extract()?;
    let mut projection: Projection<'py> = Projection::installed(py)?;
    let mut kept: Vec<&ScenarioRunResult<Bound<'py, PyAny>>> = Vec::new();
    for result in results {
        let name = &result.scenario_name;
        if projection.resource_terminal_recorded(name, &format!("sql_scenario:{name}"))? {
            kept.push(result);
        }
    }
    let mut fail_count: usize = 0;
    let (mut assets, mut checks, mut scenarios) = (Vec::new(), Vec::new(), Vec::new());
    for result in &kept {
        fail_count += usize::from(scenario_failed(result, local));
        projection.scenario = Some(result.scenario_name.clone());
        assets.extend(seed_assets(
            &projection,
            &result.seed_results.iter().collect::<Vec<_>>(),
            None,
        )?);
        assets.extend(function_assets(
            &projection,
            &result.function_results.iter().collect::<Vec<_>>(),
            None,
        )?);
        assets.extend(model_assets(
            &projection,
            &result.model_results.iter().collect::<Vec<_>>(),
            None,
        )?);
        projection.scenario = None;
        checks.push(scenario_check(py, result)?);
        scenarios.push(scenario_result(py, result)?);
    }
    let mut summary: Bound<'py, PyDict> = summary(
        py,
        &[
            ("pass_count", kept.len() - fail_count),
            ("fail_count", fail_count),
            ("total_count", kept.len()),
        ],
    )?;
    if let Some(duration) = duration_ms {
        summary = without_none(
            py,
            vec![
                ("pass_count", any(py, kept.len() - fail_count)?),
                ("fail_count", any(py, fail_count)?),
                ("total_count", any(py, kept.len())?),
                ("duration_ms", rounded(py, duration)?),
            ],
        )?;
    }
    emitted(
        &projection,
        Document {
            command: "scenario test".to_owned(),
            status: outcome_status(fail_count),
            summary,
            assets,
            checks,
        },
        Extras {
            scenarios,
            execution: Some(namespace_execution(
                py,
                run_namespace,
                namespace_source.map_or_else(|| any(py, "unset"), Ok)?,
            )?),
            ..Extras::default()
        },
    )
}

/// Warn about a failed result projection, then format a minimal valid document.
fn degraded_document(
    py: Python<'_>,
    (command, status): (String, &str),
    error: &Bound<'_, PyAny>,
    execution_succeeded: bool,
) -> PyResult<String> {
    let completion: &str = if execution_succeeded {
        "warehouse execution completed successfully"
    } else {
        "execution result remains authoritative"
    };
    let stderr: Bound<'_, PyAny> = py.import("sys")?.getattr("stderr")?;
    stderr.call_method1(
        "write",
        (format!(
            "warning: integration output degraded: {}; {completion}\n",
            error.str()?
        ),),
    )?;
    stderr.call_method0("flush")?;
    let payload: Bound<'_, PyDict> = dict(
        py,
        vec![
            ("version", any(py, JSON_VERSION)?),
            ("command", any(py, command)?),
            ("status", any(py, status)?),
            ("summary", PyDict::new(py).into_any()),
            ("assets", PyList::empty(py).into_any()),
            ("checks", PyList::empty(py).into_any()),
            ("projection_degraded", any(py, true)?),
        ],
    )?;
    Ok(indented_json(payload.as_any())? + "\n")
}

/// Python entry for `format_build_execution_json`.
#[python_entry("format_build_execution_json", keywords = BUILD_OPTIONS)]
fn format_build_execution_json_keywords<'py>(arguments: KeywordArguments<'py>) -> PyResult<String> {
    let result = BuildExecutionResult::read(&arguments.value("result")?)?;
    let (options, inputs) = read_build_json(&arguments)?;
    format_build_execution_json(&result, &options, inputs)
}
