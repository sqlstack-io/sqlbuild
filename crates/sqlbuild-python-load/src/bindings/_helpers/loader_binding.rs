//! `run_sqlload_loader`: one `@loader`'s run on SQLLoad's engine, its Python table called through SQLBuild's runtime module.

use std::sync::Arc;

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, pyfunction};
use pyo3::types::PyDict;
use sqlload::committed_rows::types::CommittedRows;
use sqlload::loader::models::{PlanOptions, TypedCursors};
use sqlload::python_sources::models::PythonSource;
use sqlload::python_sources::types::PythonHost;

use crate::bindings::_helpers::run_binding::{committed_rows, run_report, session_connections};
use crate::bindings::models::SqlloadCancel;
use crate::runs::main::run_project::run_project;
use crate::runs::models::LoaderHost;
use crate::sessions::main::join_session_closes::join_session_closes;
use crate::sessions::models::SessionCloses;

/// Load `loader` (an `EngineLoaderRun`: its project text, Python source, reload, whether a type change may rebuild its table, and cursor window, typed by family or in the cursor's own type) through `sessions`, stopping when `cancel` is cancelled; the report `run_sqlload_project` gives, calling `on_rows` with the rows committed so far after each commit.
#[pyfunction]
#[pyo3(signature = (*, loader, sessions, on_rows = None, cancel = None))]
pub(crate) fn run_sqlload_loader(
    loader: &Bound<'_, PyAny>,
    sessions: &Bound<'_, PyDict>,
    on_rows: Option<Py<PyAny>>,
    cancel: Option<Py<SqlloadCancel>>,
) -> PyResult<String> {
    let text = |name: &str| -> PyResult<Option<String>> { loader.getattr(name)?.extract() };
    let source: PythonSource =
        serde_json::from_str(&loader.getattr("source")?.extract::<String>()?).map_err(|error| {
            PyValueError::new_err(format!("cannot read the loader's Python source: {error}"))
        })?;
    let options = PlanOptions {
        reload: loader.getattr("reload")?.extract()?,
        start_cursor: text("start_cursor")?,
        end_cursor: text("end_cursor")?,
        typed_cursors: TypedCursors {
            start_ts: text("start_cursor_ts")?,
            end_ts: text("end_cursor_ts")?,
            start_int: text("start_cursor_int")?,
            end_int: text("end_cursor_int")?,
        },
        cancel: cancel.map(|handle| handle.get().cancel.clone()),
        rebuild_allowed: loader.getattr("rebuild_allowed")?.extract()?,
        ..PlanOptions::default()
    };
    let project: String = loader.getattr("project")?.extract()?;
    let closes = SessionCloses::default();
    let connections = session_connections(sessions, &closes)?;
    let committed: Option<CommittedRows> = on_rows.map(committed_rows);
    let host: Arc<dyn PythonHost> = Arc::new(LoaderHost {
        run: loader.clone().unbind(),
    });
    let run = loader
        .py()
        .detach(move || {
            let run = run_project(
                (&project, vec![source], Some(host)),
                connections,
                (options, Vec::new()),
                (committed, None),
            );
            join_session_closes(&closes);
            run
        })
        .map_err(PyRuntimeError::new_err)?;
    Ok(run_report(run))
}
