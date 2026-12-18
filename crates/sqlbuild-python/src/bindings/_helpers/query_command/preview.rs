//! `sqb preview`: run one model's query read-only on the active target and show its first rows.

use std::time::Instant;

use pyo3::prelude::{
    Bound, PyAny, PyAnyMethods, PyErr, PyModule, PyModuleMethods, PyResult, Python,
};
use pyo3::types::{PyDict, PyDictMethods, PyFrozenSet, PyString, PyStringMethods, PyTuple};
use pyo3::wrap_pyfunction;
use sqlbuild_core::json::main::dumps::dumps;
use sqlbuild_core::json::models::{JsonDialect, JsonInteger, JsonValue, StdlibJsonOptions};
use sqlbuild_python_base::boundary::main::error_text_fields::error_text_fields;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::main::raised_message::raised_message;
use sqlbuild_python_base::native_host::main::write_console::write_console;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::{ErrorId, RecordId};
use sqlbuild_python_front::contracts::main::resolve_target_config::resolve_target_config;
use sqlbuild_python_front::contracts::main::resolve_target_name::resolve_target_name;

use crate::bindings::_helpers::plan_command::plan::plan_pipeline;
use crate::bindings::_helpers::query_command::project::{
    ProjectAdapter, ProjectInputs, project_adapter,
};
use crate::bindings::_helpers::query_command::query::{render, run_sql};
use crate::bindings::_helpers::query_command::query_values::{display_text, json_cell};

/// The planner's code for upstreams the target hasn't built.
const MISSING_UPSTREAM_CODE: &str = "S301";
/// The alias the row limit's outer query reads the model's query as.
const PREVIEW_ALIAS: &str = "__sqb_preview";
/// The adapter that limits rows with `TOP` instead of `LIMIT`.
const TOP_ADAPTER: &str = "sqlserver";
const DEFAULT_PREVIEW_LIMIT: i64 = 100;
const UNBUILT_CODE: &str = "C330";
const NOT_SQL_CODE: &str = "C331";
const LIMIT_CODE: &str = "C332";

/// The target unbuilt upstreams were read from, and their names, when the preview deferred any.
type ReadFrom = Option<(String, Vec<String>)>;

/// What one preview read, or the upstreams it could not read.
enum Preview<'py> {
    Rows {
        result: Bound<'py, PyAny>,
        sql: String,
        read_from: ReadFrom,
        seconds: f64,
    },
    /// The upstreams no target it may read has built, and the target it deferred to, if any.
    Unbuilt(Vec<String>, Option<String>),
}

/// `sql` with the row limit placed in it, so the warehouse reads no more than `limit` rows.
fn limited_sql(adapter_name: &str, sql: &str, limit: i64) -> String {
    let body: &str = sql.trim().trim_end_matches(';').trim_end();
    if adapter_name == TOP_ADAPTER {
        return format!("SELECT TOP ({limit}) * FROM (\n{body}\n) AS {PREVIEW_ALIAS}");
    }
    format!("SELECT * FROM (\n{body}\n) AS {PREVIEW_ALIAS} LIMIT {limit}")
}

/// The planned model's resolved query, planning `model` alone, unbuilt upstreams read from `defer` when given.
fn planned_sql<'py>(
    project: &ProjectAdapter<'py>,
    (selected, model): (&Bound<'py, PyAny>, &str),
    defer: Option<(&str, &[String])>,
) -> PyResult<String> {
    let py: Python<'py> = selected.py();
    let options: Bound<'py, PyDict> = PyDict::new(py);
    options.set_item("project_dir", &project.project_dir)?;
    options.set_item("selected_target", selected)?;
    options.set_item("select", PyTuple::new(py, [model])?)?;
    options.set_item("json_output", true)?;
    if let Some((target, models)) = defer {
        options.set_item("defer_to", target)?;
        options.set_item("defer_only", PyFrozenSet::new(py, models)?)?;
    }
    let request: Bound<'py, PyAny> =
        new_record(py, RecordId::PlanCommandRequest, (), Some(&options))?;
    let plan: Bound<'py, PyAny> = native_field(&plan_pipeline(&request)?, "plan_output")?;
    for entry in native_field(&plan, "model_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        if native_field(&entry, "name")?.extract::<String>()? == model {
            return native_field(&entry, "resolved_sql")?.extract();
        }
    }
    Err(new_error(
        py,
        ErrorId::CliUser,
        &format!("'{model}' is not a SQL model, so it has no query to preview"),
        (Some(NOT_SQL_CODE), None),
    ))
}

/// The upstream names a planner S301 error lists, or `None` for any other error.
fn unbuilt(py: Python<'_>, error: &PyErr) -> PyResult<Option<Vec<String>>> {
    let (_, code, _) = error_text_fields(py, error)?;
    if code.as_deref() != Some(MISSING_UPSTREAM_CODE) {
        return Ok(None);
    }
    match error.value(py).getattr_opt("missing")? {
        Some(missing) => Ok(Some(missing.extract()?)),
        None => Ok(None),
    }
}

/// Plan the model, replanning with only its unbuilt upstreams deferred when `defer_to` names a target.
fn planned<'py>(
    project: &ProjectAdapter<'py>,
    (selected, model): (&Bound<'py, PyAny>, &str),
    defer_to: Option<String>,
) -> PyResult<Result<(String, ReadFrom), Preview<'py>>> {
    let py: Python<'py> = selected.py();
    let error: PyErr = match planned_sql(project, (selected, model), None) {
        Ok(sql) => return Ok(Ok((sql, None))),
        Err(error) => error,
    };
    let Some(missing) = unbuilt(py, &error)? else {
        return Err(error);
    };
    let Some(target) = defer_to else {
        return Ok(Err(Preview::Unbuilt(missing, None)));
    };
    match planned_sql(project, (selected, model), Some((&target, &missing))) {
        Ok(sql) => Ok(Ok((sql, Some((target, missing))))),
        Err(error) => match unbuilt(py, &error)? {
            Some(still) => Ok(Err(Preview::Unbuilt(still, Some(target)))),
            None => Err(error),
        },
    }
}

fn preview<'py>(
    project: &ProjectAdapter<'py>,
    (selected, model): (&Bound<'py, PyAny>, &str),
    (limit, defer_to): (i64, Option<String>),
) -> PyResult<Preview<'py>> {
    let (resolved, read_from) = match planned(project, (selected, model), defer_to)? {
        Ok(planned) => planned,
        Err(unbuilt) => return Ok(unbuilt),
    };
    let adapter_name: String = native_field(&project.adapter, "adapter_name")?.extract()?;
    let sql: String = limited_sql(&adapter_name, &resolved, limit);
    let started: Instant = Instant::now();
    let result: Bound<'py, PyAny> = run_sql(
        project,
        Some(selected.clone()),
        PyString::new(selected.py(), &sql).into_any(),
        None,
    )?;
    Ok(Preview::Rows {
        result,
        sql,
        read_from,
        seconds: started.elapsed().as_secs_f64(),
    })
}

fn integer(value: i64) -> JsonValue {
    JsonInteger::parse(&value.to_string()).map_or(JsonValue::Null, JsonValue::Integer)
}

fn texts(values: &[String]) -> JsonValue {
    JsonValue::Array(values.iter().cloned().map(JsonValue::String).collect())
}

fn optional_text(value: Option<&str>) -> JsonValue {
    value.map_or(JsonValue::Null, |text| JsonValue::String(text.into()))
}

/// Each column's name and warehouse type.
fn columns_json(result: &Bound<'_, PyAny>) -> PyResult<JsonValue> {
    let names: Vec<String> = native_field(result, "columns")?.extract()?;
    let types: Vec<Option<String>> = native_field(result, "column_types")?
        .extract::<Option<Vec<Option<String>>>>()?
        .unwrap_or_default();
    let mut columns: Vec<JsonValue> = Vec::with_capacity(names.len());
    for (index, name) in names.into_iter().enumerate() {
        let kind: Option<&str> = types.get(index).and_then(Option::as_deref);
        columns.push(JsonValue::Object(vec![
            ("name".into(), JsonValue::String(name)),
            ("type".into(), optional_text(kind)),
        ]));
    }
    Ok(JsonValue::Array(columns))
}

/// The rows as arrays of JSON cells, in column order.
fn rows_json(result: &Bound<'_, PyAny>) -> PyResult<JsonValue> {
    let mut rows: Vec<JsonValue> = Vec::new();
    for row in native_field(result, "rows")?.try_iter()? {
        let mut cells: Vec<JsonValue> = Vec::new();
        for value in row?.try_iter()? {
            let value: Bound<'_, PyAny> = value?;
            let cell: JsonValue = match json_cell(&value)? {
                Some(cell) => cell,
                None => JsonValue::String(display_text(&value)?),
            };
            cells.push(cell);
        }
        rows.push(JsonValue::Array(cells));
    }
    Ok(JsonValue::Array(rows))
}

fn json_text(value: &JsonValue) -> PyResult<String> {
    dumps(value, &JsonDialect::Stdlib(StdlibJsonOptions::new(None)))
        .map_err(|error| pyo3::exceptions::PyValueError::new_err(format!("{error:?}")))
}

/// The fields every preview document starts with.
fn header((model, target, limit): (&str, Option<&str>, i64)) -> Vec<(String, JsonValue)> {
    vec![
        ("model".into(), JsonValue::String(model.into())),
        ("target".into(), optional_text(target)),
        ("limit".into(), integer(limit)),
    ]
}

/// The preview as one JSON object: the rows with their columns, or the unbuilt upstreams.
fn preview_json(head: (&str, Option<&str>, i64), preview: &Preview<'_>) -> PyResult<String> {
    let mut fields: Vec<(String, JsonValue)> = header(head);
    match preview {
        Preview::Unbuilt(models, deferred) => {
            fields.push(("unbuilt".into(), texts(models)));
            fields.push(("defer_to".into(), optional_text(deferred.as_deref())));
        }
        Preview::Rows {
            result,
            sql,
            read_from,
            seconds,
        } => {
            let read_from: JsonValue = match read_from {
                Some((from, models)) => JsonValue::Object(vec![
                    ("target".into(), JsonValue::String(from.clone())),
                    ("models".into(), texts(models)),
                ]),
                None => JsonValue::Null,
            };
            fields.push(("columns".into(), columns_json(result)?));
            fields.push(("rows".into(), rows_json(result)?));
            fields.push(("read_from".into(), read_from));
            fields.push(("sql".into(), JsonValue::String(sql.clone())));
            fields.push(("seconds".into(), JsonValue::Float(*seconds)));
        }
    }
    json_text(&JsonValue::Object(fields))
}

/// A coded failure as the preview's JSON object, so a caller reading stdout learns why it has no rows; `None` for an uncoded error.
fn error_json(
    py: Python<'_>,
    head: (&str, Option<&str>, i64),
    error: &PyErr,
) -> PyResult<Option<String>> {
    let (_, code, help) = error_text_fields(py, error)?;
    let Some(code) = code else {
        return Ok(None);
    };
    let mut fields: Vec<(String, JsonValue)> = header(head);
    fields.push((
        "error".into(),
        JsonValue::Object(vec![
            ("code".into(), JsonValue::String(code)),
            (
                "message".into(),
                JsonValue::String(raised_message(error.value(py))?),
            ),
            ("help".into(), optional_text(help.as_deref())),
        ]),
    ));
    json_text(&JsonValue::Object(fields)).map(Some)
}

/// Why the preview shows no rows, and the two ways to get them.
fn unbuilt_error(
    py: Python<'_>,
    model: &str,
    (target, deferred): (Option<&str>, Option<&str>),
    models: &[String],
) -> PyErr {
    let on: String = match (target, deferred) {
        (Some(own), Some(other)) => format!(" in target '{own}' or '{other}'"),
        (Some(own), None) => format!(" in target '{own}'"),
        (None, Some(other)) => format!(" in this target or '{other}'"),
        (None, None) => String::new(),
    };
    new_error(
        py,
        ErrorId::CliUser,
        &format!(
            "{model} reads {} model(s) that don't exist{on}: {}",
            models.len(),
            models.join(", ")
        ),
        (
            Some(UNBUILT_CODE),
            Some(
                "build them first, or read them from another target with --defer-to <target> or the target's defer_preview_to setting",
            ),
        ),
    )
}

/// The active target's name and the target its unbuilt upstreams are read from: `--defer-to`, else its `defer_preview_to`.
fn targets(
    py: Python<'_>,
    project: &ProjectAdapter<'_>,
    (selected, given): (&Bound<'_, PyAny>, Option<String>),
) -> PyResult<(Option<String>, Option<String>)> {
    let project_config: Bound<'_, PyAny> = native_field(&project.discovered, "project_config")?;
    let local_config: Bound<'_, PyAny> = native_field(&project.discovered, "local_config")?;
    let target: Option<String> =
        match resolve_target_name(py, &project_config, &local_config, selected)? {
            Some(name) => Some(name.to_cow()?.into_owned()),
            None => None,
        };
    let defer_to: Option<String> = match (given, &target) {
        (Some(given), _) => Some(given),
        (None, Some(name)) => native_field(
            &resolve_target_config(
                py,
                &project_config,
                &local_config,
                &PyString::new(py, name).into_any(),
            )?,
            "defer_preview_to",
        )?
        .extract()?,
        (None, None) => None,
    };
    Ok((target, defer_to))
}

/// The value of an optional argument, or `None` when it wasn't passed.
fn passed<'py>(
    arguments: &KeywordArguments<'py>,
    name: &str,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    if arguments.passed(name)? {
        Ok(Some(arguments.value(name)?).filter(|value| !value.is_none()))
    } else {
        Ok(None)
    }
}

/// Run one model's query read-only with its row limit inside the query.
#[python_entry("run_preview_command", signature = (**options))]
pub(crate) fn run_preview_command(
    py: Python<'_>,
    options: Option<Bound<'_, PyDict>>,
) -> PyResult<i32> {
    let arguments: KeywordArguments<'_> = KeywordArguments::read(
        py,
        "run_preview_command",
        options,
        (
            &["project_dir", "model"],
            &["selected_target", "limit", "defer_to", "json_output"],
        ),
    )?;
    let model: String = arguments.value("model")?.extract()?;
    let limit: i64 = match passed(&arguments, "limit")? {
        Some(limit) => limit.extract()?,
        None => DEFAULT_PREVIEW_LIMIT,
    };
    if limit < 1 {
        return Err(new_error(
            py,
            ErrorId::CliUser,
            "preview --limit must be at least 1",
            (Some(LIMIT_CODE), None),
        ));
    }
    let json: bool = match passed(&arguments, "json_output")? {
        Some(json) => json.is_truthy()?,
        None => false,
    };
    let given: Option<String> = match passed(&arguments, "defer_to")? {
        Some(given) => Some(given.extract()?),
        None => None,
    };
    let selected: Bound<'_, PyAny> =
        passed(&arguments, "selected_target")?.unwrap_or_else(|| py.None().into_bound(py));
    let project: ProjectAdapter<'_> = project_adapter(
        py,
        Some(arguments.value("project_dir")?),
        ProjectInputs::Configuration,
    )?;
    let (target, defer_to) = targets(py, &project, (&selected, given))?;
    let previewed: PyResult<Preview<'_>> =
        preview(&project, (&selected, &model), (limit, defer_to));
    let head = (model.as_str(), target.as_deref(), limit);
    if json {
        let (text, failed): (String, bool) = match &previewed {
            Ok(preview) => (
                preview_json(head, preview)?,
                matches!(preview, Preview::Unbuilt(..)),
            ),
            Err(error) => match error_json(py, head, error)? {
                Some(text) => (text, true),
                None => return previewed.map(|_| 1),
            },
        };
        write_console(py, "stdout", &format!("{text}\n"))?;
        return Ok(i32::from(failed));
    }
    match previewed? {
        Preview::Unbuilt(models, deferred) => Err(unbuilt_error(
            py,
            &model,
            (target.as_deref(), deferred.as_deref()),
            &models,
        )),
        Preview::Rows {
            result, read_from, ..
        } => {
            if let Some((from, models)) = read_from {
                write_console(
                    py,
                    "stderr",
                    &format!(
                        "Unbuilt upstreams read from {from}: {}\n",
                        models.join(", ")
                    ),
                )?;
            }
            let rendered: String = render(&result, None, None)?;
            write_console(
                py,
                "stdout",
                &format!("{}\n", rendered.trim_end_matches('\n')),
            )?;
            Ok(0)
        }
    }
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_preview_command_entry, module)?)
}
