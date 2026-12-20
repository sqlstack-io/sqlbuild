//! `sqb metrics`: SQLMetric over the project's semantics, compiled in memory.

use crate::bindings::_helpers::query_command::metrics_compile::{Outcome, QueryFlags};
use crate::bindings::_helpers::query_command::metrics_compile::{
    compile_export, compile_query, validate,
};
use crate::bindings::_helpers::query_command::metrics_project::loaded_project;
use crate::bindings::_helpers::query_command::metrics_query::{Destination, query};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyDict;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::main::write_console::write_console;
use sqlmetric::catalog::models::Detail;
use sqlmetric::planner::types::Dialect;
use sqlmetric::project::models::LoadedProject;
use sqlmetric::render::types::OutputFormat;
use std::path::PathBuf;

/// The project's semantics have errors.
pub(crate) const PROJECT_INVALID: i32 = 1;

/// The semantics could not be read at all.
pub(crate) const LOAD_FAILURE: i32 = 2;

/// A name names nothing in the project.
pub(crate) const NOT_FOUND: i32 = 3;

/// The metric query cannot be planned.
pub(crate) const QUERY_INVALID: i32 = 4;

/// The warehouse could not answer the planned query.
pub(crate) const EXECUTION_FAILURE: i32 = 5;

/// The flags do not fit together.
pub(crate) const USAGE_ERROR: i32 = 64;

/// Where `sqb metrics` says diagnostics come from: the file `sqb compile --manifest` writes.
pub(crate) const SEMANTIC_PATH: &str = "target/semantic.json";

/// The document read when the project declares no semantics.
pub(crate) const EMPTY_SEMANTICS: &str = r#"{"semantic_version":1,"documents":[]}"#;

/// The keyword arguments `sqb metrics` passes.
const OPTIONAL: [&str; 18] = [
    "cli_vars",
    "selected_target",
    "action",
    "name",
    "sql",
    "view",
    "metrics",
    "group_by",
    "filters",
    "start_time",
    "end_time",
    "context",
    "dialect",
    "export",
    "format",
    "output",
    "json_output",
    "no_color",
];

/// The catalog, or every view, metric and model `name` names; fails on an unknown name.
fn schema(loaded: &LoadedProject, name: Option<&str>, format: OutputFormat) -> Outcome {
    let Some(name) = name else {
        let catalog = sqlmetric::project_catalog(&loaded.project);
        return Outcome {
            stdout: sqlmetric::render_catalog(&catalog, format),
            ..Outcome::default()
        };
    };
    let details: Vec<Detail> = sqlmetric::describe(&loaded.project, name);
    if details.is_empty() {
        return Outcome::failed(
            format!(
                "error: \"{name}\" names no view, metric or semantic model; run `sqb metrics schema` to list them\n"
            ),
            NOT_FOUND,
        );
    }
    Outcome {
        stdout: sqlmetric::render_details(&details, format),
        ..Outcome::default()
    }
}

/// `--json` as the library's output format.
fn output_format(json: bool) -> OutputFormat {
    if json {
        OutputFormat::Json
    } else {
        OutputFormat::Text
    }
}

/// The argument `name` as text, `None` when absent.
fn text(arguments: &KeywordArguments<'_>, name: &str) -> PyResult<Option<String>> {
    arguments.value(name)?.extract()
}

/// Each value of the repeatable argument `name`, split at every comma when `split` holds, as clap's `value_delimiter` splits it.
fn listed(arguments: &KeywordArguments<'_>, name: &str, split: bool) -> PyResult<Vec<String>> {
    let given: Bound<'_, PyAny> = arguments.value(name)?;
    let values: Vec<String> = if given.is_none() {
        Vec::new()
    } else {
        given.extract()?
    };
    if !split {
        return Ok(values);
    }
    Ok(values
        .iter()
        .flat_map(|value| value.split(','))
        .map(str::to_owned)
        .collect())
}

/// The dialect `--dialect` names.
fn dialect(name: Option<&str>) -> Dialect {
    match name {
        Some("bigquery") => Dialect::Bigquery,
        Some("databricks") => Dialect::Databricks,
        _ => Dialect::Duckdb,
    }
}

/// The query flags of one invocation.
fn query_flags(arguments: &KeywordArguments<'_>) -> PyResult<QueryFlags> {
    Ok(QueryFlags {
        sql: text(arguments, "sql")?,
        view: text(arguments, "view")?,
        metrics: listed(arguments, "metrics", true)?,
        group_by: listed(arguments, "group_by", true)?,
        filters: listed(arguments, "filters", false)?,
        start_time: text(arguments, "start_time")?,
        end_time: text(arguments, "end_time")?,
        context: listed(arguments, "context", false)?,
        dialect: dialect(text(arguments, "dialect")?.as_deref()),
    })
}

/// `sqb metrics compile`: an export with `--export`, a query with query flags, otherwise validation.
fn compile(
    loaded: &LoadedProject,
    flags: &QueryFlags,
    (export, format): (bool, OutputFormat),
) -> Outcome {
    if !export {
        return match flags.is_set() {
            true => compile_query(loaded, flags, format),
            false => validate(loaded, format),
        };
    }
    let only_view: bool = flags.sql.is_none()
        && flags.metrics.is_empty()
        && flags.group_by.is_empty()
        && flags.filters.is_empty()
        && flags.start_time.is_none()
        && flags.end_time.is_none()
        && flags.context.is_empty();
    match (&flags.view, only_view) {
        (Some(view), true) => compile_export(loaded, (view, flags.dialect, format)),
        _ => Outcome::failed(
            "error: --export needs --view and takes no other query flag\n".to_owned(),
            USAGE_ERROR,
        ),
    }
}

/// Run one `sqb metrics` invocation and return its exit code.
pub(crate) fn run_metrics_command(
    py: Python<'_>,
    options: Option<Bound<'_, PyDict>>,
) -> PyResult<i32> {
    let arguments: KeywordArguments<'_> = KeywordArguments::read(
        py,
        "run_metrics_command",
        options,
        (&["project_dir"], &OPTIONAL),
    )?;
    let format: OutputFormat = output_format(arguments.flag("json_output")?);
    let action: Option<String> = text(&arguments, "action")?;
    let flags: QueryFlags = query_flags(&arguments)?;
    let selected_target: Option<String> = text(&arguments, "selected_target")?;
    let (project, loaded) = loaded_project(
        py,
        arguments.value("project_dir")?,
        (arguments.value("cli_vars")?, selected_target.clone()),
    )?;
    let outcome: Outcome = match loaded {
        Err(error) => Outcome::failed(format!("error: {error}\n"), LOAD_FAILURE),
        Ok(loaded) => match action.as_deref() {
            Some("schema") => schema(&loaded, text(&arguments, "name")?.as_deref(), format),
            Some("query") => query(
                &project,
                (&loaded, &flags),
                (
                    &Destination {
                        selected_target,
                        format: text(&arguments, "format")?.as_deref().unwrap_or("table"),
                        output: text(&arguments, "output")?.map(PathBuf::from),
                    },
                    &arguments.value("cli_vars")?,
                ),
            )?,
            _ => compile(&loaded, &flags, (arguments.flag("export")?, format)),
        },
    };
    if !outcome.stderr.is_empty() {
        write_console(py, "stderr", &outcome.stderr)?;
    }
    if !outcome.stdout.is_empty() {
        write_console(py, "stdout", &outcome.stdout)?;
    }
    Ok(outcome.code)
}
