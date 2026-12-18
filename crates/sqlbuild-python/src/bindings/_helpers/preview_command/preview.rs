//! `sqb preview`: run one model's query read-only on the active target and show its first rows.

use std::time::Instant;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyFrozenSet, PyString, PyStringMethods, PyTuple};
use pyo3::{pyfunction, wrap_pyfunction};
use sqlbuild_core::json::main::dumps::dumps;
use sqlbuild_core::json::models::{JsonDialect, JsonInteger, JsonValue, StdlibJsonOptions};
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::{ErrorId, RecordId};
use sqlbuild_python_front::contracts::main::resolve_target_config::resolve_target_config;
use sqlbuild_python_front::contracts::main::resolve_target_name::resolve_target_name;
use sqlbuild_python_compile::compile_driver::main::stages::discover_project_inputs::discover_project_inputs;

use crate::bindings::_helpers::plan_command::plan::plan_pipeline;
use crate::bindings::_helpers::query_command::query::render;
use crate::bindings::_helpers::query_command::query_values::{display_text, json_cell};

/// The planner's code for upstreams the target hasn't built.
const MISSING_UPSTREAM_CODE: &str = "S301";
/// The alias the row limit's outer query reads the model's query as.
const PREVIEW_ALIAS: &str = "__sqb_preview";
const UNBUILT_CODE: &str = "C330";

fn user_error(py: Python<'_>, message: &str, help: Option<&str>) -> PyErr {
    new_error(py, ErrorId::CliUser, message, (Some(UNBUILT_CODE), help))
}

/// What one preview read, or the upstreams it could not read.
enum Preview<'py> {
    Rows {
        result: Bound<'py, PyAny>,
        sql: String,
        read_from: Option<(String, Vec<String>)>,
        seconds: f64,
    },
    /// The upstreams no target it may read has built, and the target it deferred to, if any.
    Unbuilt(Vec<String>, Option<String>),
}

/// `sql` with the row limit placed in it, so the warehouse reads no more than `limit` rows.
pub(crate) fn limited_sql(adapter_name: &str, sql: &str, limit: i64) -> String {
    let body: &str = sql.trim().trim_end_matches(';').trim_end();
    if adapter_name == "sqlserver" {
        return format!("SELECT TOP ({limit}) * FROM (\n{body}\n) AS {PREVIEW_ALIAS}");
    }
    format!("SELECT * FROM (\n{body}\n) AS {PREVIEW_ALIAS} LIMIT {limit}")
}

/// The planned model entry's resolved query, planning `model` alone, unbuilt upstreams read from `defer` when given.
fn planned_sql<'py>(
    py: Python<'py>,
    (arguments, project_dir): (&KeywordArguments<'py>, &Bound<'py, PyAny>),
    model: &str,
    defer: Option<(&str, &[String])>,
) -> PyResult<(String, Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let options: Bound<'py, PyDict> = PyDict::new(py);
    options.set_item("project_dir", project_dir)?;
    options.set_item("selected_target", arguments.value("selected_target")?)?;
    options.set_item("select", PyTuple::new(py, [model])?)?;
    options.set_item("json_output", true)?;
    if let Some((target, models)) = defer {
        options.set_item("defer_to", target)?;
        options.set_item("defer_only", PyFrozenSet::new(py, models)?)?;
    }
    let request: Bound<'py, PyAny> = new_record(py, RecordId::PlanCommandRequest, (), Some(&options))?;
    let (pipeline, adapter, connection_config) = plan_pipeline(&request)?;
    let plan: Bound<'py, PyAny> = native_field(&pipeline, "plan_output")?;
    for entry in native_field(&plan, "model_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        if native_field(&entry, "name")?.extract::<String>()? == model {
            let sql: String = native_field(&entry, "resolved_sql")?.extract()?;
            return Ok((sql, adapter, connection_config));
        }
    }
    Err(new_error(
        py,
        ErrorId::CliUser,
        &format!("'{model}' is not a SQL model, so it has no query to preview"),
        (Some("C331"), None),
    ))
}

/// The upstream names a planner S301 error lists, or `None` for any other error.
fn unbuilt(py: Python<'_>, error: &PyErr) -> PyResult<Option<Vec<String>>> {
    let value: &Bound<'_, PyAny> = error.value(py);
    let code: Option<String> = value.getattr("code").ok().and_then(|c| c.extract().ok());
    if code.as_deref() != Some(MISSING_UPSTREAM_CODE) {
        return Ok(None);
    }
    Ok(Some(value.getattr("missing")?.extract()?))
}

fn preview<'py>(
    py: Python<'py>,
    (arguments, project_dir): (&KeywordArguments<'py>, &Bound<'py, PyAny>),
    (model, limit, defer_to): (&str, i64, Option<String>),
) -> PyResult<Preview<'py>> {
    let (planned, read_from) = match planned_sql(py, (arguments, project_dir), model, None) {
        Ok(planned) => (planned, None),
        Err(error) => {
            let Some(missing) = unbuilt(py, &error)? else {
                return Err(error);
            };
            let Some(target) = defer_to else {
                return Ok(Preview::Unbuilt(missing, None));
            };
            match planned_sql(py, (arguments, project_dir), model, Some((&target, &missing))) {
                Ok(planned) => (planned, Some((target, missing))),
                Err(error) => {
                    let Some(still) = unbuilt(py, &error)? else {
                        return Err(error);
                    };
                    return Ok(Preview::Unbuilt(still, Some(target)));
                }
            }
        }
    };
    let (resolved, adapter, connection_config) = planned;
    let adapter_name: String = native_field(&adapter, "adapter_name")?.extract()?;
    let sql: String = limited_sql(&adapter_name, &resolved, limit);
    let connection: Bound<'py, PyAny> = adapter.call_method1("connect", (connection_config,))?;
    let started: Instant = Instant::now();
    let queried: PyResult<Bound<'py, PyAny>> = call_with(
        &native_field(&adapter, "query")?,
        &[
            ("connection", connection.clone()),
            ("sql", PyString::new(py, &sql).into_any()),
            ("limit", py.None().into_bound(py)),
        ],
    );
    let seconds: f64 = started.elapsed().as_secs_f64();
    let closed: PyResult<Bound<'py, PyAny>> = adapter.call_method1("close", (connection,));
    let result: Bound<'py, PyAny> = queried?;
    closed?;
    Ok(Preview::Rows {
        result,
        sql,
        read_from,
        seconds,
    })
}

fn integer(value: i64) -> JsonValue {
    JsonInteger::parse(&value.to_string()).map_or(JsonValue::Null, JsonValue::Integer)
}

fn texts(values: &[String]) -> JsonValue {
    JsonValue::Array(values.iter().cloned().map(JsonValue::String).collect())
}

/// The preview as one JSON object: the rows with their columns, or the unbuilt upstreams.
fn preview_json(
    (model, target, limit): (&str, Option<&str>, i64),
    preview: &Preview<'_>,
) -> PyResult<String> {
    let mut fields: Vec<(String, JsonValue)> = vec![
        ("model".into(), JsonValue::String(model.into())),
        (
            "target".into(),
            target.map_or(JsonValue::Null, |t| JsonValue::String(t.into())),
        ),
        ("limit".into(), integer(limit)),
    ];
    match preview {
        Preview::Unbuilt(models, deferred) => {
            fields.push(("unbuilt".into(), texts(models)));
            fields.push((
                "defer_to".into(),
                deferred.clone().map_or(JsonValue::Null, JsonValue::String),
            ));
        }
        Preview::Rows {
            result,
            sql,
            read_from,
            seconds,
        } => {
            let names: Vec<String> = native_field(result, "columns")?.extract()?;
            let types: Vec<Option<String>> = native_field(result, "column_types")?
                .extract()
                .unwrap_or_default();
            let columns: Vec<JsonValue> = names
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    JsonValue::Object(vec![
                        ("name".into(), JsonValue::String(name.clone())),
                        (
                            "type".into(),
                            types
                                .get(index)
                                .cloned()
                                .flatten()
                                .map_or(JsonValue::Null, JsonValue::String),
                        ),
                    ])
                })
                .collect();
            let mut rows: Vec<JsonValue> = Vec::new();
            for row in native_field(result, "rows")?.try_iter()? {
                let mut cells: Vec<JsonValue> = Vec::new();
                for value in row?.try_iter()? {
                    let value: Bound<'_, PyAny> = value?;
                    cells.push(match json_cell(&value)? {
                        Some(cell) => cell,
                        None => JsonValue::String(display_text(&value)?),
                    });
                }
                rows.push(JsonValue::Array(cells));
            }
            fields.push(("columns".into(), JsonValue::Array(columns)));
            fields.push(("rows".into(), JsonValue::Array(rows)));
            fields.push((
                "read_from".into(),
                match read_from {
                    Some((from, models)) => JsonValue::Object(vec![
                        ("target".into(), JsonValue::String(from.clone())),
                        ("models".into(), texts(models)),
                    ]),
                    None => JsonValue::Null,
                },
            ));
            fields.push(("sql".into(), JsonValue::String(sql.clone())));
            fields.push(("seconds".into(), JsonValue::Float(*seconds)));
        }
    }
    dumps(
        &JsonValue::Object(fields),
        &JsonDialect::Stdlib(StdlibJsonOptions::new(None)),
    )
    .map_err(|error| pyo3::exceptions::PyValueError::new_err(format!("{error:?}")))
}

/// A coded failure as the preview's JSON object, so a caller reading stdout learns why it has no rows.
fn error_json((model, target, limit): (&str, Option<&str>, i64), error: &Bound<'_, PyAny>) -> PyResult<String> {
    let text = |name: &str| -> PyResult<JsonValue> {
        Ok(match error.getattr(name).ok().filter(|value| !value.is_none()) {
            Some(value) => JsonValue::String(value.str()?.to_cow()?.into_owned()),
            None => JsonValue::Null,
        })
    };
    let message: JsonValue = match text("message")? {
        JsonValue::Null => JsonValue::String(error.str()?.to_cow()?.into_owned()),
        message => message,
    };
    dumps(
        &JsonValue::Object(vec![
            ("model".into(), JsonValue::String(model.into())),
            (
                "target".into(),
                target.map_or(JsonValue::Null, |t| JsonValue::String(t.into())),
            ),
            ("limit".into(), integer(limit)),
            (
                "error".into(),
                JsonValue::Object(vec![
                    ("code".into(), text("code")?),
                    ("message".into(), message),
                    ("help".into(), text("help")?),
                ]),
            ),
        ]),
        &JsonDialect::Stdlib(StdlibJsonOptions::new(None)),
    )
    .map_err(|error| pyo3::exceptions::PyValueError::new_err(format!("{error:?}")))
}

/// Why the preview shows no rows, and the two ways to get them.
fn unbuilt_message(
    model: &str,
    (target, deferred): (Option<&str>, Option<&str>),
    models: &[String],
) -> (String, String) {
    let on: String = match (target, deferred) {
        (Some(t), Some(d)) => format!(" in target '{t}' or '{d}'"),
        (Some(t), None) => format!(" in target '{t}'"),
        (None, Some(d)) => format!(" in this target or '{d}'"),
        (None, None) => String::new(),
    };
    (
        format!(
            "{model} reads {} model(s) that don't exist{on}: {}",
            models.len(),
            models.join(", ")
        ),
        "build them first, or read them from another target with --defer-to <target> or the target's defer_preview_to setting".into(),
    )
}

/// Run one model's query read-only with its row limit inside the query.
#[pyfunction]
#[pyo3(signature = (**options))]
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
    let limit: i64 = if arguments.passed("limit")? {
        arguments.value("limit")?.extract::<Option<i64>>()?.unwrap_or(100)
    } else {
        100
    };
    if limit < 1 {
        return Err(new_error(
            py,
            ErrorId::CliUser,
            "preview --limit must be at least 1",
            (Some("C332"), None),
        ));
    }
    let json: bool = arguments.passed("json_output")? && arguments.value("json_output")?.is_truthy()?;
    let mut project_dir: Bound<'_, PyAny> = arguments.value("project_dir")?;
    if project_dir.is_none() {
        project_dir = PyModule::import(py, "pathlib")?.getattr("Path")?.call_method0("cwd")?;
    }
    let discovered: Bound<'_, PyAny> = discover_project_inputs(
        py,
        Some(sqlbuild_python_base::boundary::main::keywords::keywords(
            py,
            &[("project_dir", project_dir.clone())],
        )?),
    )?;
    let selected: Bound<'_, PyAny> = if arguments.passed("selected_target")? {
        arguments.value("selected_target")?
    } else {
        py.None().into_bound(py)
    };
    let project_config: Bound<'_, PyAny> = native_field(&discovered, "project_config")?;
    let local_config: Bound<'_, PyAny> = native_field(&discovered, "local_config")?;
    let target: Option<String> = resolve_target_name(py, &project_config, &local_config, &selected)?
        .map(|name| name.to_cow().map(|text| text.into_owned()))
        .transpose()?;
    let given: Option<String> = if arguments.passed("defer_to")? {
        arguments.value("defer_to")?.extract()?
    } else {
        None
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
    let previewed: PyResult<Preview<'_>> =
        preview(py, (&arguments, &project_dir), (&model, limit, defer_to));
    if json {
        let header = (model.as_str(), target.as_deref(), limit);
        let (text, failed): (String, bool) = match &previewed {
            Ok(preview) => (
                preview_json(header, preview)?,
                matches!(preview, Preview::Unbuilt(..)),
            ),
            Err(error) if error.value(py).hasattr("code")? => {
                (error_json(header, error.value(py))?, true)
            }
            Err(_) => return previewed.map(|_| 1),
        };
        pyo3::types::PyModule::import(py, "builtins")?
            .getattr("print")?
            .call1((text,))?;
        return Ok(i32::from(failed));
    }
    let preview: Preview<'_> = previewed?;
    match &preview {
        Preview::Unbuilt(models, deferred) => {
            let (message, help) =
                unbuilt_message(&model, (target.as_deref(), deferred.as_deref()), models);
            Err(user_error(py, &message, Some(&help)))
        }
        Preview::Rows {
            result, read_from, ..
        } => {
            let print = pyo3::types::PyModule::import(py, "builtins")?.getattr("print")?;
            if let Some((from, models)) = read_from {
                let stderr = pyo3::types::PyModule::import(py, "sys")?.getattr("stderr")?;
                let keywords: Bound<'_, PyDict> = PyDict::new(py);
                keywords.set_item("file", stderr)?;
                print.call(
                    (format!(
                        "Unbuilt upstreams read from {from}: {}",
                        models.join(", ")
                    ),),
                    Some(&keywords),
                )?;
            }
            print.call1((render(result, None, None)?.trim_end_matches('\n'),))?;
            Ok(0)
        }
    }
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_preview_command, module)?)
}
