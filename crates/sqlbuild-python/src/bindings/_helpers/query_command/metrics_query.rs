//! `sqb metrics query`: answer a metric query on a DuckDB or MotherDuck target and print its rows.

use std::io::Read;
use std::path::{Path, PathBuf};

use pyo3::exceptions::PyException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::PyString;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlmetric::ir::models::{Column, SemanticModel, SemanticProject};
use sqlmetric::planner::models::PlannedQuery;
use sqlmetric::project::models::LoadedProject;
use sqlmetric::render::types::RowFormat;

use crate::bindings::_helpers::query_command::metrics::{EXECUTION_FAILURE, USAGE_ERROR};
use crate::bindings::_helpers::query_command::metrics_compile::{Outcome, QueryFlags, planned};
use crate::bindings::_helpers::query_command::project::ProjectAdapter;
use crate::bindings::_helpers::query_command::query::run_sql;

/// The adapters whose SQL is the planner's own DuckDB SQL.
const DUCKDB_ADAPTERS: [&str; 2] = ["duckdb", "motherduck"];
/// The bytes every DuckDB database file holds at offset 8.
const DUCKDB_MAGIC: &[u8; 4] = b"DUCK";
const PARQUET_FORMAT: &str = "parquet";

/// Where the query runs and how its result is written.
pub(crate) struct Destination<'a> {
    pub selected_target: Option<String>,
    pub format: &'a str,
    pub output: Option<PathBuf>,
}

/// Whether `path` is an existing DuckDB database file, which `--output` must never overwrite.
fn is_duckdb_file(path: &Path) -> bool {
    let mut head: [u8; 12] = [0; 12];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .is_ok_and(|()| &head[8..12] == DUCKDB_MAGIC)
}

/// Why the flags do not fit together, if they do not.
fn usage_problem(adapter_name: &str, destination: &Destination<'_>) -> Option<String> {
    if !DUCKDB_ADAPTERS.contains(&adapter_name) {
        return Some(format!(
            "error: sqb metrics query runs on DuckDB and MotherDuck targets, not {adapter_name}; \
             `sqb metrics compile --dialect` writes BigQuery and Databricks SQL\n"
        ));
    }
    match &destination.output {
        None if destination.format == PARQUET_FORMAT => {
            Some("error: --format parquet writes a file; name it with --output\n".to_owned())
        }
        Some(output) if is_duckdb_file(output) => Some(format!(
            "error: --output names the DuckDB database {}, which query only reads\n",
            output.display()
        )),
        _ => None,
    }
}

/// A warehouse failure as text, or the error itself when it is not an exception, such as an interrupt.
fn failure_text(py: Python<'_>, error: PyErr) -> PyResult<String> {
    if !error.is_instance_of::<PyException>(py) {
        return Err(error);
    }
    let value: Bound<'_, PyAny> = error.value(py).clone().into_any();
    let message: Bound<'_, PyAny> = match native_field(&value, "message") {
        Ok(message) if !message.is_none() => message,
        _ => value,
    };
    Ok(message.str()?.to_string())
}

/// Run `sql` on the selected target, or the default one.
fn run<'py>(
    project: &ProjectAdapter<'py>,
    selected: Option<&str>,
    sql: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = project.adapter.py();
    let target: Option<Bound<'py, PyAny>> = selected.map(|name| PyString::new(py, name).into_any());
    run_sql(project, target, PyString::new(py, sql).into_any(), None)
}

/// One result row, each value as text or NULL.
fn text_row(row: PyResult<Bound<'_, PyAny>>) -> PyResult<Vec<Option<String>>> {
    row?.try_iter()?
        .map(|cell| cell?.extract::<Option<String>>())
        .collect()
}

/// The rows of `sql` on the target, each value as text or NULL.
fn text_rows(
    project: &ProjectAdapter<'_>,
    selected: Option<&str>,
    sql: &str,
) -> PyResult<Vec<Vec<Option<String>>>> {
    native_field(&run(project, selected, sql)?, "rows")?
        .try_iter()?
        .map(text_row)
        .collect()
}

/// Each column of `relation` and its type as the target describes them; empty when it cannot.
fn described(project: &ProjectAdapter<'_>, selected: Option<&str>, relation: &str) -> Vec<Column> {
    let Ok(rows) = text_rows(project, selected, &format!("DESCRIBE {relation}")) else {
        return Vec::new();
    };
    rows.into_iter()
        .filter_map(|row| match row.as_slice() {
            [Some(name), Some(data_type), ..] => Some(Column {
                name: name.clone(),
                data_type: Some(data_type.clone()),
            }),
            _ => None,
        })
        .collect()
}

/// `column` with its type from `described` when it declares none.
fn typed_column(column: Column, described: &[Column]) -> Column {
    let found: Option<String> = described
        .iter()
        .find(|found| found.name.eq_ignore_ascii_case(&column.name))
        .and_then(|found| found.data_type.clone());
    Column {
        data_type: column.data_type.or(found),
        name: column.name,
    }
}

/// `model` with the column types it leaves out read from the target, or every column when it declares none.
fn typed_model(
    mut model: SemanticModel,
    project: &ProjectAdapter<'_>,
    selected: Option<&str>,
) -> SemanticModel {
    let complete: bool = model
        .columns
        .as_ref()
        .is_some_and(|columns| columns.iter().all(|column| column.data_type.is_some()));
    if complete {
        return model;
    }
    let described: Vec<Column> = described(project, selected, &model.relation);
    model.columns = match model.columns.take() {
        Some(declared) => Some(
            declared
                .into_iter()
                .map(|column| typed_column(column, &described))
                .collect(),
        ),
        None => Some(described).filter(|columns| !columns.is_empty()),
    };
    model
}

/// The project with the column types it leaves out read from the target, for planning only.
fn with_column_types(
    semantic: &SemanticProject,
    project: &ProjectAdapter<'_>,
    selected: Option<&str>,
) -> SemanticProject {
    SemanticProject {
        semantic_models: semantic
            .semantic_models
            .iter()
            .cloned()
            .map(|model| typed_model(model, project, selected))
            .collect(),
        ..semantic.clone()
    }
}

/// The result as text for stdout, or empty once it is written to `--output`; or why the query failed.
fn answered(
    project: &ProjectAdapter<'_>,
    planned: &PlannedQuery,
    destination: &Destination<'_>,
) -> PyResult<Result<String, String>> {
    let py: Python<'_> = project.adapter.py();
    let selected: Option<&str> = destination.selected_target.as_deref();
    if let (PARQUET_FORMAT, Some(output)) = (destination.format, &destination.output) {
        let absolute: PathBuf = match std::path::absolute(output) {
            Ok(absolute) => absolute,
            Err(error) => return Ok(Err(format!("cannot resolve {}: {error}", output.display()))),
        };
        let sql: String = format!(
            "COPY ({}) TO '{}' (FORMAT parquet)",
            sqlmetric::sorted_sql(planned, false),
            absolute.to_string_lossy().replace('\'', "''")
        );
        return match run(project, selected, &sql) {
            Ok(_) => Ok(Ok(String::new())),
            Err(error) => Ok(Err(failure_text(py, error)?)),
        };
    }
    let rows: Vec<Vec<Option<String>>> =
        match text_rows(project, selected, &sqlmetric::sorted_sql(planned, true)) {
            Ok(rows) => rows,
            Err(error) => return Ok(Err(failure_text(py, error)?)),
        };
    let format: RowFormat = match destination.format {
        "csv" => RowFormat::Csv,
        "json" => RowFormat::Json,
        _ => RowFormat::Table,
    };
    let text: String = sqlmetric::render_rows(planned, &rows, format);
    match &destination.output {
        Some(output) => Ok(std::fs::write(output, text)
            .map(|()| String::new())
            .map_err(|error| format!("cannot write {}: {error}", output.display()))),
        None => Ok(Ok(text)),
    }
}

/// Plan the query over the project with the target's column types, run it on the target and print or write its rows.
pub(crate) fn query(
    project: &ProjectAdapter<'_>,
    (loaded, flags): (&LoadedProject, &QueryFlags),
    destination: &Destination<'_>,
) -> PyResult<Outcome> {
    let adapter_name: String = native_field(&project.adapter, "adapter_name")?.extract()?;
    if let Some(message) = usage_problem(&adapter_name, destination) {
        return Ok(Outcome::failed(message, USAGE_ERROR));
    }
    let typed: SemanticProject = with_column_types(
        &loaded.project,
        project,
        destination.selected_target.as_deref(),
    );
    let (mut stderr, planned) = match planned(loaded, flags, &typed) {
        (stderr, Ok(planned)) => (stderr, planned),
        (stderr, Err(code)) => return Ok(Outcome::failed(stderr, code)),
    };
    match answered(project, &planned, destination)? {
        Ok(stdout) => Ok(Outcome {
            stdout,
            stderr,
            code: 0,
        }),
        Err(message) => {
            stderr.push_str(&format!("error: {message}\n"));
            Ok(Outcome::failed(stderr, EXECUTION_FAILURE))
        }
    }
}
