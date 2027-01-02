//! A plan pipeline whose ClickHouse `replace` sinks carry what their existing table drops for the columns their model no longer has, or SQLLoad's refusal to drop it.

use std::collections::HashMap;

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyString, PyTuple};
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::compile_driver::main::planned_sink_checks::planned_sink_checks;
use sqlbuild_python_front::compile_driver::models::PlannedSinkCheck;
use sqlbuild_python_load::runs::main::plan_sink_changes::plan_sink_changes;
use sqlbuild_python_load::runs::models::SinkChanges;
use sqlbuild_python_planner::planner_entries::constants::SINK_KEY_REFUSED_CODE;
use sqlbuild_python_project::compiled_views::main::compiled_models::inferred_columns::inferred_columns;
use sqlbuild_python_project::compiled_views::main::compiled_models::star_flags::star_flags;
use sqlbuild_python_project::compiled_views::main::project::compiled_models::compiled_models;

/// How to get past [`SINK_KEY_REFUSED_CODE`].
const SINK_KEY_REFUSED_HELP: &str =
    "keep the column in the model, or change what uses it, as the message says";
/// Why a sink's changes aren't checked when compile couldn't infer its model's columns.
const COLUMNS_UNKNOWN: &str = "its model's columns aren't known until it builds";
/// Why a sink's changes aren't checked when it delivers the model's table as it is, whose columns compile doesn't see.
const DELIVERS_EXISTING: &str =
    "it delivers the model's existing table, whose columns compile doesn't see";
/// The sink entry action of a sink delivering the model's table as it is.
const EXISTING_TABLE_ACTION: &str = "existing_table";

/// `pipeline` with each ClickHouse `replace` sink its plan delivers carrying SQLLoad's changes to its existing table, planned from its model's column names, or its refusal; a sink whose changes couldn't be checked, such as one whose destination is unreachable, carries why instead.
pub(crate) fn with_sink_changes<'py>(
    discovered: &Bound<'py, PyAny>,
    pipeline: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = pipeline.py();
    let plan: Bound<'py, PyAny> = native_field(pipeline, "plan_output")?;
    let project: Bound<'py, PyAny> = native_field(pipeline, "project")?;
    let target: String = native_field(&project, "effective_target_name")?
        .extract::<Option<String>>()?
        .unwrap_or_default();
    let mut checks: HashMap<String, PlannedSinkCheck> =
        planned_sink_checks(discovered, (&project, &plan), &target)?
            .into_iter()
            .map(|check| (check.node.clone(), check))
            .collect();
    if checks.is_empty() {
        return Ok(pipeline.clone());
    }
    let columns: HashMap<String, Option<Vec<String>>> = model_columns(&project)?;
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    for entry in native_field(&plan, "sink_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let name: String = native_field(&entry, "name")?.extract()?;
        let checked: bool = native_field(&entry, "privilege_refusal")?.is_none()
            && !native_field(&entry, "windowed")?.is_truthy()?
            && !native_field(&entry, "reload")?.is_truthy()?;
        let Some(check) = checks.remove(&name).filter(|_| checked) else {
            entries.push(entry);
            continue;
        };
        let existing: bool = native_field(&entry, "action")?.eq(EXISTING_TABLE_ACTION)?;
        let names: Option<Vec<String>> = columns.get(&check.model).cloned().flatten();
        let planned: Result<SinkChanges, String> = names
            .filter(|_| !existing)
            .ok_or_else(|| {
                if existing {
                    DELIVERS_EXISTING
                } else {
                    COLUMNS_UNKNOWN
                }
                .to_owned()
            })
            .and_then(|names| {
                let (text, sessions) = check.project?;
                py.detach(move || plan_sink_changes(&text, sessions, names))
            });
        entries.push(replaced(&entry, &changed_fields(py, &name, planned)?)?);
    }
    let plan: Bound<'py, PyAny> = replaced(
        &plan,
        &[("sink_entries", PyTuple::new(py, entries)?.into_any())],
    )?;
    replaced(pipeline, &[("plan_output", plan)])
}

/// Each compiled model's column names, by model name; `None` for a model whose columns compile couldn't infer, or may have inferred only in part, as it selects a `*`.
fn model_columns(project: &Bound<'_, PyAny>) -> PyResult<HashMap<String, Option<Vec<String>>>> {
    let mut columns: HashMap<String, Option<Vec<String>>> = HashMap::new();
    for model in compiled_models(project)?.try_iter()? {
        let model: Bound<'_, PyAny> = model?;
        let inferred: Bound<'_, PyAny> = inferred_columns(&model)?;
        let names: Option<Vec<String>> = if inferred.is_none() || star_flags(&model)?.0 {
            None
        } else {
            let mut names: Vec<String> = Vec::new();
            for column in inferred.try_iter()? {
                names.push(native_field(&column?, "name")?.extract()?);
            }
            Some(names).filter(|names| !names.is_empty())
        };
        columns.insert(native_field(&model, "name")?.extract()?, names);
    }
    Ok(columns)
}

/// The sink entry fields `planned` sets on the sink `name`: its changes and any refusal, else why it wasn't checked.
fn changed_fields<'py>(
    py: Python<'py>,
    name: &str,
    planned: Result<SinkChanges, String>,
) -> PyResult<Vec<(&'static str, Bound<'py, PyAny>)>> {
    let planned: SinkChanges = match planned.and_then(|planned| match planned.unchecked {
        Some(reason) => Err(reason),
        None => Ok(planned),
    }) {
        Ok(planned) => planned,
        Err(reason) => {
            return Ok(vec![(
                "changes_unchecked",
                PyString::new(py, &reason).into_any(),
            )]);
        }
    };
    let mut changes: Vec<Bound<'py, PyAny>> = Vec::new();
    for change in planned.changes {
        changes.push((change.change, change.name, change.detail).into_bound_py_any(py)?);
    }
    let mut fields: Vec<(&'static str, Bound<'py, PyAny>)> =
        vec![("changes", PyTuple::new(py, changes)?.into_any())];
    if let Some(refusal) = planned.refusal {
        let refusal: Bound<'py, PyAny> = new_record_with(
            py,
            RecordId::PlanWarning,
            &[
                ("model_name", PyString::new(py, name).into_any()),
                (
                    "severity",
                    enum_member(py, RecordId::WarningSeverity, "ERROR")?,
                ),
                ("message", PyString::new(py, &refusal).into_any()),
                ("code", PyString::new(py, SINK_KEY_REFUSED_CODE).into_any()),
                ("help", PyString::new(py, SINK_KEY_REFUSED_HELP).into_any()),
            ],
        )?;
        fields.push(("privilege_refusal", refusal));
    }
    Ok(fields)
}
