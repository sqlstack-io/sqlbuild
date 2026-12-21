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
/// The adapter whose connection opens its database file read-only on request; MotherDuck refuses the setting.
const READ_ONLY_ADAPTER: &str = "duckdb";
/// DuckDB's write-ahead log beside a database file.
const WAL_SUFFIX: &str = ".wal";
/// A statement every reachable target answers, run first so a failed connection exits before planning.
const REACHABLE_SQL: &str = "SELECT 1";
/// The bytes every DuckDB database file holds at offset 8.
const DUCKDB_MAGIC: &[u8; 4] = b"DUCK";
const PARQUET_FORMAT: &str = "parquet";

/// Where the query runs and how its result is written.
pub(crate) struct Destination<'a> {
    pub selected_target: Option<String>,
    pub format: &'a str,
    pub output: Option<PathBuf>,
}

/// How each statement reaches the target: the project, its `--vars`, and whether to open the database read-only.
type Target<'t, 'py> = (&'t ProjectAdapter<'py>, &'t Bound<'py, PyAny>, bool);

/// Whether `path` is an existing DuckDB database file, which `--output` must never overwrite.
fn is_duckdb_file(path: &Path) -> bool {
    let mut head: [u8; 12] = [0; 12];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .is_ok_and(|()| &head[8..12] == DUCKDB_MAGIC)
}

/// Whether `path` is the write-ahead log of an existing DuckDB database file.
fn is_duckdb_log(path: &Path) -> bool {
    path.to_str()
        .and_then(|text| text.strip_suffix(WAL_SUFFIX))
        .is_some_and(|database| is_duckdb_file(Path::new(database)))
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
        Some(output) if is_duckdb_file(output) || is_duckdb_log(output) => Some(format!(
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

/// The result of `sql` on the selected target, or why the warehouse could not answer it.
fn run<'py>(
    (project, cli_vars, read_only): Target<'_, 'py>,
    selected: Option<&str>,
    sql: &str,
) -> PyResult<Result<Bound<'py, PyAny>, String>> {
    let py: Python<'py> = project.adapter.py();
    let target: Option<Bound<'py, PyAny>> = selected.map(|name| PyString::new(py, name).into_any());
    match run_sql(
        project,
        target,
        (PyString::new(py, sql).into_any(), None),
        (Some(cli_vars), read_only),
    ) {
        Ok(result) => Ok(Ok(result)),
        Err(error) => Ok(Err(failure_text(py, error)?)),
    }
}

/// The rows of `sql`, each value as text or NULL, or why the warehouse could not answer it.
fn text_rows(
    target: Target<'_, '_>,
    selected: Option<&str>,
    sql: &str,
) -> PyResult<Result<Vec<Vec<Option<String>>>, String>> {
    match run(target, selected, sql)? {
        Ok(result) => Ok(Ok(native_field(&result, "rows")?
            .try_iter()?
            .map(text_row)
            .collect::<PyResult<_>>()?)),
        Err(message) => Ok(Err(message)),
    }
}

/// One result row, each value as text or NULL.
fn text_row(row: PyResult<Bound<'_, PyAny>>) -> PyResult<Vec<Option<String>>> {
    row?.try_iter()?
        .map(|cell| cell?.extract::<Option<String>>())
        .collect()
}

/// Each column of `relation` and its type as the target describes them; empty when it cannot, as when the relation is missing.
fn described(
    target: Target<'_, '_>,
    selected: Option<&str>,
    relation: &str,
) -> PyResult<Vec<Column>> {
    let Ok(rows) = text_rows(target, selected, &format!("DESCRIBE {relation}"))? else {
        return Ok(Vec::new());
    };
    Ok(rows
        .into_iter()
        .filter_map(|row| match row.as_slice() {
            [Some(name), Some(data_type), ..] => Some(Column {
                name: name.clone(),
                data_type: Some(data_type.clone()),
            }),
            _ => None,
        })
        .collect())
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
    (target, selected): (Target<'_, '_>, Option<&str>),
) -> PyResult<SemanticModel> {
    let complete: bool = model
        .columns
        .as_ref()
        .is_some_and(|columns| columns.iter().all(|column| column.data_type.is_some()));
    if complete {
        return Ok(model);
    }
    let described: Vec<Column> = described(target, selected, &model.relation)?;
    model.columns = match model.columns.take() {
        Some(declared) => Some(
            declared
                .into_iter()
                .map(|column| typed_column(column, &described))
                .collect(),
        ),
        None => Some(described).filter(|columns| !columns.is_empty()),
    };
    Ok(model)
}

/// The project with the column types it leaves out read from the target, for planning only.
fn with_column_types(
    semantic: &SemanticProject,
    reach: (Target<'_, '_>, Option<&str>),
) -> PyResult<SemanticProject> {
    Ok(SemanticProject {
        semantic_models: semantic
            .semantic_models
            .iter()
            .cloned()
            .map(|model| typed_model(model, reach))
            .collect::<PyResult<_>>()?,
        ..semantic.clone()
    })
}

/// The result as text for stdout, or empty once it is written to `--output`; or why the query failed.
fn answered(
    target: Target<'_, '_>,
    planned: &PlannedQuery,
    destination: &Destination<'_>,
) -> PyResult<Result<String, String>> {
    let selected: Option<&str> = destination.selected_target.as_deref();
    if let (PARQUET_FORMAT, Some(output)) = (destination.format, &destination.output) {
        let absolute: PathBuf = match std::path::absolute(output) {
            Ok(absolute) => absolute,
            Err(error) => return Ok(Err(format!("cannot resolve {}: {error}", output.display()))),
        };
        let Some(path) = absolute.to_str() else {
            return Ok(Err(format!(
                "cannot write {}: the path is not UTF-8",
                output.display()
            )));
        };
        let sql: String = format!(
            "COPY ({}) TO '{}' (FORMAT parquet)",
            sqlmetric::sorted_sql(planned, false),
            path.replace('\'', "''")
        );
        return Ok(run(target, selected, &sql)?.map(|_| String::new()));
    }
    let rows: Vec<Vec<Option<String>>> =
        match text_rows(target, selected, &sqlmetric::sorted_sql(planned, true))? {
            Ok(rows) => rows,
            Err(message) => return Ok(Err(message)),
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

/// Check the target answers, plan the query with its column types, run it on the target and print or write its rows.
pub(crate) fn query(
    project: &ProjectAdapter<'_>,
    (loaded, flags): (&LoadedProject, &QueryFlags),
    (destination, cli_vars): (&Destination<'_>, &Bound<'_, PyAny>),
) -> PyResult<Outcome> {
    let adapter_name: String = native_field(&project.adapter, "adapter_name")?.extract()?;
    if let Some(message) = usage_problem(&adapter_name, destination) {
        return Ok(Outcome::failed(message, USAGE_ERROR));
    }
    let target: Target<'_, '_> = (project, cli_vars, adapter_name == READ_ONLY_ADAPTER);
    let selected: Option<&str> = destination.selected_target.as_deref();
    if let Err(message) = run(target, selected, REACHABLE_SQL)? {
        return Ok(Outcome::failed(
            format!("error: {message}\n"),
            EXECUTION_FAILURE,
        ));
    }
    let typed: SemanticProject = with_column_types(&loaded.project, (target, selected))?;
    let (mut stderr, planned) = match planned(loaded, flags, &typed) {
        (stderr, Ok(planned)) => (stderr, planned),
        (stderr, Err(code)) => return Ok(Outcome::failed(stderr, code)),
    };
    match answered(target, &planned, destination)? {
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
