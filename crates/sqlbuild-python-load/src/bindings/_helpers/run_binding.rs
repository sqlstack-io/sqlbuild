//! `run_sqlload_project`: a SQLLoad project's load from Python, with the GIL released while it runs.

use std::collections::BTreeMap;

use pyo3::exceptions::{PyKeyError, PyRuntimeError};
use pyo3::prelude::{Bound, Py, PyAny, PyResult, Python, pyfunction};
use pyo3::types::{PyAnyMethods, PyDict, PyDictMethods};
use serde_json::{Value, json};
use sqlload::adapters::session::models::SessionConnection;
use sqlload::committed_rows::types::CommittedRows;
use sqlload::load_cancel::models::LoadCancel;
use sqlload::loader::models::{PlanOptions, TypedCursors};

use crate::bindings::constants::{ADAPTER, DATABASE, DESCRIPTION, OPENER, OPTIONS, SUPPORTS};
use crate::bindings::models::SqlloadCancel;
use crate::runs::main::run_project::run_project;
use crate::runs::models::{LoadedTable, ProjectRun};
use crate::runs::types::TableHeard;
use crate::sessions::main::join_session_closes::join_session_closes;
use crate::sessions::main::session_connection::session_connection;
use crate::sessions::models::SessionCloses;

/// Load `project` (SQLLoad TOML) through `sessions`, with `hooks` = `(on_rows, on_table, cancel)`: stopping when `cancel` (a `SqlloadCancel`) is cancelled, calling `on_rows` with the rows committed so far after each commit and `on_table` once per table with the keywords `table`, `rows` (or `None`), `error` (or `None`) as the report records them and `required`, the names in `plan`'s required tables it is, as it finishes or, for a table that never ran, once the load ends; `{tables, planned, missing}` JSON, nothing loaded when `plan`'s required tables miss.
#[pyfunction]
#[pyo3(signature = (*, project, sessions, plan, hooks = (None, None, None)))]
pub(crate) fn run_sqlload_project(
    project: &str,
    sessions: &Bound<'_, PyDict>,
    plan: LoadPlan,
    hooks: LoadHooks,
) -> PyResult<String> {
    let (on_rows, on_table, cancel) = hooks;
    let cancel: Option<LoadCancel> = cancel.map(|handle| handle.get().cancel.clone());
    let committed: Option<CommittedRows> = on_rows.map(committed_rows);
    let heard: Option<TableHeard> = on_table.map(table_heard);
    let run: ProjectRun = detached_load(
        (project, sessions),
        plan,
        |project, (connections, options, require)| {
            run_project(
                (&project, Vec::new(), None),
                connections,
                (PlanOptions { cancel, ..options }, require),
                (committed, heard),
            )
        },
    )?;
    Ok(run_report(run))
}

/// `run` as the JSON report Python reads: `{tables, planned, missing}`, each table's rows or error.
pub(crate) fn run_report(run: ProjectRun) -> String {
    let rows: Vec<Value> = run
        .tables
        .into_iter()
        .map(|table| {
            json!({
                "table": table.table,
                "rows": table.loaded.as_ref().ok(),
                "error": table.loaded.as_ref().err(),
                "changes": table.changes,
                "warnings": table.warnings,
                "retryable": table.retryable,
                "route": table.route,
            })
        })
        .collect();
    json!({"tables": rows, "planned": run.planned, "missing": run.missing}).to_string()
}

/// `on_rows` as SQLLoad's committed-rows callback, called from the committing table's thread with the interpreter attached only for the call; an error it raises is reported as unraisable and the load goes on.
pub(crate) fn committed_rows(on_rows: Py<PyAny>) -> CommittedRows {
    std::sync::Arc::new(move |total: u64| {
        Python::attach(|py| {
            if let Err(error) = on_rows.call1(py, (total,)) {
                error.write_unraisable(py, None);
            }
        });
    })
}

/// `on_table` as the run's per-table callback: called with the keywords `table`, `rows` (`None` when it failed or never ran) and `error` (`None` when it loaded), as the report records them, and `required`, the plan's required tables it is, with the interpreter attached only for the call; an error it raises is reported as unraisable and the load goes on.
pub(crate) fn table_heard(on_table: Py<PyAny>) -> TableHeard {
    std::sync::Arc::new(move |table: &LoadedTable, required: &[String]| {
        let (rows, error): (Option<u64>, Option<&str>) = match &table.loaded {
            Ok(rows) => (Some(*rows), None),
            Err(error) => (None, Some(error.as_str())),
        };
        Python::attach(|py| {
            let heard: Bound<'_, PyDict> = PyDict::new(py);
            let told = heard
                .set_item("table", table.table.as_str())
                .and_then(|()| heard.set_item("rows", rows))
                .and_then(|()| heard.set_item("error", error))
                .and_then(|()| heard.set_item("required", required.to_vec()))
                .and_then(|()| on_table.call(py, (), Some(&heard)));
            if let Err(failure) = told {
                failure.write_unraisable(py, None);
            }
        });
    })
}

/// A run's `(on_rows, on_table, cancel)` from Python.
pub(crate) type LoadHooks = (
    Option<Py<PyAny>>,
    Option<Py<PyAny>>,
    Option<Py<SqlloadCancel>>,
);

/// SQLLoad's connections, plan options and required tables for one plan or run from Python.
pub(crate) type LoadRequest = (
    BTreeMap<String, SessionConnection>,
    PlanOptions,
    Vec<String>,
);

/// A plan or run's `(select, require, (reload, rebuild_allowed))` from Python: the tables it selects and requires, whether it reloads them, and whether a type change that needs a table rebuild goes ahead.
pub(crate) type LoadPlan = (Vec<String>, Vec<String>, ((bool, bool), LoadWindow));

/// A run's cursor window as SQLLoad's typed flags: the start and end timestamps, then the start and end integers; each table reads its own family's.
pub(crate) type LoadWindow = (
    (Option<String>, Option<String>),
    (Option<String>, Option<String>),
);

/// `work` on `project` and its load request (`sessions` and the plan), with the GIL released until it returns and its sessions have closed.
pub(crate) fn detached_load<T: Send>(
    (project, sessions): (&str, &Bound<'_, PyDict>),
    (select, require, ((reload, rebuild_allowed), ((start_ts, end_ts), (start_int, end_int)))): LoadPlan,
    work: impl FnOnce(String, LoadRequest) -> Result<T, String> + Send,
) -> PyResult<T> {
    let options = PlanOptions {
        select,
        reload,
        rebuild_allowed,
        typed_cursors: TypedCursors {
            start_ts,
            end_ts,
            start_int,
            end_int,
        },
        ..PlanOptions::default()
    };
    let closes = SessionCloses::default();
    let request: LoadRequest = (session_connections(sessions, &closes)?, options, require);
    let project: String = project.to_owned();
    sessions
        .py()
        .detach(move || {
            let done = work(project, request);
            join_session_closes(&closes);
            done
        })
        .map_err(PyRuntimeError::new_err)
}

/// Each of `sessions`, `{adapter, database, opener, description, supports}` and optional `options` (its connection's SQLLoad keys, as a JSON object) by name, as SQLLoad's session connection, its sessions' closes kept in `closes`.
pub(crate) fn session_connections(
    sessions: &Bound<'_, PyDict>,
    closes: &SessionCloses,
) -> PyResult<BTreeMap<String, SessionConnection>> {
    let mut connections: BTreeMap<String, SessionConnection> = BTreeMap::new();
    for (name, session) in sessions.iter() {
        let session: &Bound<'_, PyDict> = session.cast()?;
        let opener: Py<PyAny> = required(session, OPENER)?.unbind();
        let connection = session_connection(
            &required(session, ADAPTER)?.extract::<String>()?,
            required(session, DATABASE)?.extract()?,
            (
                opener,
                required(session, DESCRIPTION)?.extract()?,
                required(session, SUPPORTS)?.extract()?,
            ),
            (
                session
                    .get_item(OPTIONS)?
                    .map(|method| method.extract::<Option<String>>())
                    .transpose()?
                    .flatten(),
                closes,
            ),
        )
        .map_err(PyRuntimeError::new_err)?;
        connections.insert(name.extract()?, connection);
    }
    Ok(connections)
}

fn required<'py>(session: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    session
        .get_item(key)?
        .ok_or_else(|| PyKeyError::new_err(format!("a load session needs `{key}`")))
}
