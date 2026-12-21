//! Scenario executor results read into plain rows and runtime artifact inputs.

use sqlbuild_analysis::compiler::main::scenario_expected_comparison_sql::scenario_expected_comparison_sql;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use pyo3::exceptions::PyOSError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyTuple;
use sqlbuild_core::scenario_command::main::build_local_runtime_artifacts::build_local_runtime_artifacts;
use sqlbuild_core::scenario_command::main::build_runtime_artifacts::build_runtime_artifacts;
use sqlbuild_core::scenario_command::main::write_runtime_artifacts::write_runtime_artifacts;
use sqlbuild_core::scenario_command::models::{
    AssertionRow, CodedText, ExpectationSql, ExpectedRow, FixtureStatements, FunctionStatements,
    LocalRuntimeInputs, ModelArtifactEntry, NamedStatements, ScenarioResultRow,
    WarehouseRuntimeInputs,
};
use sqlbuild_host::entries::models::AdapterHost;
use sqlbuild_host::models::{ExecutionStatus, ScenarioRunResult};
use sqlbuild_host::types::ResultEnum;

use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

const SQL_EVENT_KIND: &str = "sql";
const PASS_STATUS: &str = "PASS";
const FAIL_STATUS: &str = "FAIL";
const RUN_DIR: &str = "run";
const SCENARIOS_DIR: &str = "scenarios";
const LOCAL_DIR: &str = "local";

fn items<'py>(value: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyAny>>> {
    value.try_iter()?.collect()
}

fn enum_value(value: &Bound<'_, PyAny>) -> PyResult<String> {
    native_field(value, "value")?.extract()
}

fn result_error(
    (code, message, help): (&Option<String>, &Option<String>, &Option<String>),
) -> Option<CodedText> {
    message.as_ref().map(|message| CodedText {
        code: code.clone(),
        message: message.clone(),
        help: help.clone(),
    })
}

/// One `ScenarioRunResult` as its result row shows it.
pub(crate) fn scenario_result_row(
    py: Python<'_>,
    result: &ScenarioRunResult<Bound<'_, PyAny>>,
) -> PyResult<ScenarioResultRow> {
    Ok(ScenarioResultRow {
        name: result.scenario_name.clone(),
        status: result
            .local_status
            .map_or_else(
                || {
                    if result.status == ExecutionStatus::Success {
                        PASS_STATUS
                    } else {
                        FAIL_STATUS
                    }
                },
                |status| status.value(),
            )
            .to_owned(),
        local: result.local_status.is_some(),
        duration_ms: result.duration_ms,
        error: result_error((
            &result.error_code,
            &result.error_message,
            &result.error_help,
        )),
        retained: result.retained,
        retained_relations: result.retained_relations.clone(),
        local_duckdb_path: result.local_duckdb_path.as_ref().map(|path| {
            path.to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/")
        }),
        expected: result
            .expected_results
            .iter()
            .map(|expected| ExpectedRow {
                model_name: expected.model_name.clone(),
                failed: expected.status == ExecutionStatus::Failed,
                actual_row_count: expected.actual_row_count,
                expected_row_count: expected.expected_row_count,
                mismatched_row_count: expected.mismatched_row_count,
                missing_row_count: expected.missing_row_count,
                error: result_error((
                    &expected.error_code,
                    &expected.error_message,
                    &expected.error_help,
                )),
            })
            .collect(),
        assertions: result
            .assertion_results
            .iter()
            .map(|assertion| {
                let first_sample = match assertion.sample_rows.first() {
                    Some(row) => Some(PyTuple::new(py, row)?.str()?.extract()?),
                    None => None,
                };
                Ok(AssertionRow {
                    name: assertion.name.clone(),
                    failed: assertion.status == ExecutionStatus::Failed,
                    failing_row_count: assertion.failing_row_count,
                    first_sample,
                    error: result_error((
                        &assertion.error_code,
                        &assertion.error_message,
                        &assertion.error_help,
                    )),
                })
            })
            .collect::<PyResult<_>>()?,
    })
}

/// The SQL contents of an executed result's lifecycle events.
fn sql_statements(result: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let mut statements: Vec<String> = Vec::new();
    for event in items(&native_field(result, "lifecycle_events")?)? {
        if enum_value(&native_field(&event, "kind")?)? == SQL_EVENT_KIND {
            statements.push(native_field(&event, "content")?.extract()?);
        }
    }
    Ok(statements)
}

/// The SQL each fixture of an executed scenario ran to create its table.
fn fixture_statements(result: &Bound<'_, PyAny>) -> PyResult<Vec<FixtureStatements>> {
    items(&native_field(result, "fixture_results")?)?
        .iter()
        .map(|fixture| {
            Ok(FixtureStatements {
                kind: enum_value(&native_field(fixture, "kind")?)?,
                logical_name: native_field(fixture, "logical_name")?.extract()?,
                statements: sql_statements(fixture)?,
            })
        })
        .collect()
}

fn cleanup_statements(cleanup: &Bound<'_, PyAny>) -> PyResult<Option<Vec<String>>> {
    if cleanup.is_none() {
        return Ok(None);
    }
    sql_statements(cleanup).map(Some)
}

/// Each expected comparison and assertion of a plan, rendered for `adapter`.
fn expectation_sql(
    scenario_plan: &Bound<'_, PyAny>,
    adapter: &Bound<'_, PyAny>,
) -> PyResult<ExpectationSql> {
    let py: Python<'_> = adapter.py();
    let mut expectations: ExpectationSql = ExpectationSql::default();
    for expected in items(&native_field(scenario_plan, "expected_expectations")?)? {
        let actual_relation: String = call_with(
            &host_entry(py, AdapterHost::ResolveRelationLocationQualifiedName)?,
            &[
                ("adapter", adapter.clone()),
                ("location", native_field(&expected, "actual_destination")?),
            ],
        )?
        .extract()?;
        let compared: Option<Vec<String>> =
            native_field(&expected, "compared_columns")?.extract()?;
        let sql: String = scenario_expected_comparison_sql(
            (
                &format!("SELECT * FROM {actual_relation}"),
                &native_field(&expected, "expected_sql")?.extract::<String>()?,
            ),
            compared.as_deref(),
            None,
            &adapter
                .call_method0("render_set_difference_operator")?
                .extract::<String>()?,
            adapter
                .call_method0("sql_analysis_dialect")?
                .extract::<Option<String>>()?
                .as_deref(),
        );
        expectations
            .expected
            .push((native_field(&expected, "model_name")?.extract()?, sql));
    }
    for assertion in items(&native_field(scenario_plan, "assertion_expectations")?)? {
        expectations.assertions.push((
            native_field(&assertion, "name")?.extract()?,
            native_field(&assertion, "sql")?.extract()?,
        ));
    }
    Ok(expectations)
}

fn scenario_run_dir(target_dir: &Path, scenario_plan: &Bound<'_, PyAny>) -> PyResult<PathBuf> {
    let name: String = native_field(scenario_plan, "name")?.extract()?;
    Ok(target_dir.join(RUN_DIR).join(SCENARIOS_DIR).join(name))
}

fn written(root: &Path, result: std::io::Result<()>) -> PyResult<()> {
    result.map_err(|error| PyOSError::new_err(format!("{error}: {}", root.display())))
}

/// Write executed warehouse scenario lifecycle SQL under `target/run/scenarios/<name>/`.
pub(crate) fn write_warehouse_runtime_target(
    target_dir: &Path,
    (adapter, scenario_plan, result): (&Bound<'_, PyAny>, &Bound<'_, PyAny>, &Bound<'_, PyAny>),
) -> PyResult<()> {
    let named = |values: Bound<'_, PyAny>, field: &str| -> PyResult<Vec<NamedStatements>> {
        items(&values)?
            .iter()
            .map(|value| {
                Ok(NamedStatements {
                    name: native_field(value, field)?.extract()?,
                    statements: sql_statements(value)?,
                })
            })
            .collect()
    };
    let inputs: WarehouseRuntimeInputs = WarehouseRuntimeInputs {
        prepare_cleanup: cleanup_statements(&native_field(result, "prepare_cleanup_result")?)?,
        fixtures: fixture_statements(result)?,
        seeds: named(native_field(result, "seed_results")?, "seed_name")?,
        models: named(native_field(result, "model_results")?, "model_name")?,
        model_entries: items(&native_field(scenario_plan, "model_entries")?)?
            .iter()
            .map(|entry| {
                Ok(ModelArtifactEntry {
                    name: native_field(entry, "name")?.extract()?,
                    relative_path: native_field(entry, "relative_path")?.extract()?,
                })
            })
            .collect::<PyResult<_>>()?,
        expectations: expectation_sql(scenario_plan, adapter)?,
        final_cleanup: cleanup_statements(&native_field(result, "cleanup_result")?)?,
    };
    let root: PathBuf = scenario_run_dir(target_dir, scenario_plan)?;
    written(
        &root,
        write_runtime_artifacts(&root, &build_runtime_artifacts(&inputs)),
    )
}

fn function_statements(
    entry: &Bound<'_, PyAny>,
    adapter: &Bound<'_, PyAny>,
) -> PyResult<FunctionStatements> {
    let destination: Bound<'_, PyAny> = native_field(entry, "destination")?;
    let qualified: Bound<'_, PyAny> = native_field(&destination, "qualified_name")?;
    let destination_name: Bound<'_, PyAny> = if qualified.is_truthy()? {
        qualified
    } else {
        native_field(&destination, "name")?
    };
    let language: Bound<'_, PyAny> = native_field(entry, "language")?;
    let rendered: Bound<'_, PyAny> = call_with(
        &native_field(adapter, "render_create_function")?,
        &[
            ("destination", destination_name),
            ("arguments", native_field(entry, "arguments")?),
            ("returns", native_field(entry, "returns")?),
            ("body_sql", native_field(entry, "body_sql")?),
            ("return_columns", native_field(entry, "return_columns")?),
            ("language", language.clone()),
            ("runtime_version", native_field(entry, "runtime_version")?),
            ("entry_point", native_field(entry, "entry_point")?),
            ("packages", native_field(entry, "packages")?),
            ("dataframe", native_field(entry, "dataframe")?),
        ],
    )?;
    Ok(FunctionStatements {
        relative_path: native_field(entry, "relative_path")?.extract()?,
        language: enum_value(&language)?,
        statements: items(&rendered)?
            .iter()
            .map(|statement| statement.extract())
            .collect::<PyResult<_>>()?,
    })
}

/// Write local replay SQL under `target/run/scenarios/<name>/local/`.
pub(crate) fn write_local_runtime_target(
    target_dir: &Path,
    (adapter, scenario_plan, result): (&Bound<'_, PyAny>, &Bound<'_, PyAny>, &Bound<'_, PyAny>),
) -> PyResult<()> {
    let local_plan: Bound<'_, PyAny> = match native_field(result, "local_execution_plan")? {
        plan if plan.is_truthy()? => plan,
        _ => scenario_plan.clone(),
    };
    let executed: HashSet<String> = items(&native_field(result, "function_results")?)?
        .iter()
        .map(|function| native_field(function, "function_name")?.extract())
        .collect::<PyResult<_>>()?;
    let mut functions: Vec<FunctionStatements> = Vec::new();
    for entry in items(&native_field(&local_plan, "function_entries")?)? {
        if executed.contains(&native_field(&entry, "name")?.extract::<String>()?) {
            functions.push(function_statements(&entry, adapter)?);
        }
    }
    let inputs: LocalRuntimeInputs = LocalRuntimeInputs {
        fixtures: fixture_statements(result)?,
        functions,
        models: items(&native_field(&local_plan, "model_entries")?)?
            .iter()
            .map(|entry| {
                Ok((
                    native_field(entry, "relative_path")?.extract()?,
                    native_field(entry, "resolved_sql")?.extract()?,
                ))
            })
            .collect::<PyResult<_>>()?,
        expectations: expectation_sql(&local_plan, adapter)?,
    };
    let root: PathBuf = scenario_run_dir(target_dir, scenario_plan)?.join(LOCAL_DIR);
    written(
        &root,
        write_runtime_artifacts(&root, &build_local_runtime_artifacts(&inputs)),
    )
}
