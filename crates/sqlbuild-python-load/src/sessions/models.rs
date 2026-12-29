//! A SQLBuild warehouse connection as SQLLoad's caller connection, and one session on it.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlload::adapters::contract::models::TableName;
use sqlload::adapters::session::errors::SessionError;
use sqlload::adapters::session::models::Primitive;
use sqlload::adapters::session::types::{CallerConnection, CallerSession};
use sqlload::sql_api::models::SqlRows;

use crate::sessions::_helpers::closes::{close_on_own_thread, join_closes};
use crate::sessions::_helpers::failures::session_error;
use crate::sessions::constants::{
    BIGQUERY_JOB, BIGQUERY_TABLE, COPY_IN, DATA, EXECUTE, EXECUTE_BOUND, FILE, FOLDER, JOB,
    LOAD_PARQUET, PARAMETERS, PATH, QUERY, QUERY_ARROW, QUERY_NAMED, QUERY_TEXT,
    REMOVE_VOLUME_DIRECTORY, STAGE, STAGE_FILES, STATEMENT, TABLE, WRITE_ROWS,
};

/// A target's warehouse connection: `opener` returns a new Python `LoadSession` each time SQLLoad opens one.
#[derive(Debug)]
pub struct PythonConnection {
    pub opener: Py<PyAny>,
    /// What the connection connects as, for SQLLoad's destination check line.
    pub description: String,
    /// The calls beyond statements and queries its sessions implement, as the Python side declares them.
    pub supports: Vec<Primitive>,
    /// Where its sessions' closes are kept for the load to join.
    pub closes: SessionCloses,
}

/// One Python `LoadSession`, closed on a thread of its own when SQLLoad drops it, which its load joins before it returns.
#[derive(Debug)]
pub struct PythonSession {
    pub session: Option<Py<PyAny>>,
    pub closes: SessionCloses,
}

/// The threads closing one load's dropped sessions, which the load joins before it returns to Python, so no close still calls into Python as the interpreter finalizes.
#[derive(Debug, Clone, Default)]
pub struct SessionCloses(pub(crate) Arc<Mutex<Vec<JoinHandle<()>>>>);

/// Joins its load's session closes when dropped: as the load's work returns, or as a panic unwinds out of it. Dropped without the GIL.
#[derive(Debug)]
pub struct JoinClosesOnDrop(pub SessionCloses);

impl Drop for JoinClosesOnDrop {
    fn drop(&mut self) {
        join_closes(&self.0);
    }
}

impl CallerConnection for PythonConnection {
    fn open(&self) -> Result<Arc<dyn CallerSession>, SessionError> {
        Python::attach(|py| {
            let session: Py<PyAny> = self
                .opener
                .bind(py)
                .call0()
                .map_err(|error| session_error(py, &error))?
                .unbind();
            Ok(Arc::new(PythonSession {
                session: Some(session),
                closes: self.closes.clone(),
            }) as Arc<dyn CallerSession>)
        })
    }

    fn describe(&self) -> String {
        self.description.clone()
    }

    fn supports(&self, primitive: Primitive) -> bool {
        self.supports.contains(&primitive)
    }
}

impl PythonSession {
    /// `method` called with `keywords`, its answer read by `read`, a Python exception as SQLLoad's session error.
    fn call<T>(
        &self,
        method: &str,
        keywords: impl for<'py> FnOnce(&Bound<'py, PyDict>) -> PyResult<()>,
        read: impl for<'py> FnOnce(&Bound<'py, PyAny>) -> PyResult<T>,
    ) -> Result<T, SessionError> {
        let Some(session) = &self.session else {
            return Err(SessionError::new("the load session is closed"));
        };
        Python::attach(|py| {
            let arguments: Bound<'_, PyDict> = PyDict::new(py);
            keywords(&arguments)
                .and_then(|()| session.bind(py).call_method(method, (), Some(&arguments)))
                .and_then(|answer| read(&answer))
                .map_err(|error| session_error(py, &error))
        })
    }

    /// `method` called with the keywords `first` and `second`, its answer read by `read`; a byte slice goes as bytes.
    fn keyword_call<T, U, V>(
        &self,
        method: &str,
        (first, second): ((&str, U), (&str, V)),
        read: impl for<'py> FnOnce(&Bound<'py, PyAny>) -> PyResult<T>,
    ) -> Result<T, SessionError>
    where
        U: for<'py> IntoPyObject<'py>,
        V: for<'py> IntoPyObject<'py>,
    {
        let keywords = |arguments: &Bound<'_, PyDict>| {
            arguments.set_item(first.0, first.1)?;
            arguments.set_item(second.0, second.1)
        };
        self.call(method, keywords, read)
    }

    /// `method` called with `text` as the keyword `key` and the local folder `into` it writes files to, its answer read by `read`.
    fn folder_call<T>(
        &self,
        method: &str,
        (key, text): (&str, &str),
        into: &Path,
        read: impl for<'py> FnOnce(&Bound<'py, PyAny>) -> PyResult<T>,
    ) -> Result<T, SessionError> {
        self.keyword_call(
            method,
            ((key, text), (FOLDER, into.to_string_lossy())),
            read,
        )
    }
}

impl CallerSession for PythonSession {
    fn execute(&self, statement: &str) -> Result<(), SessionError> {
        self.call(
            EXECUTE,
            |keywords| keywords.set_item(STATEMENT, statement),
            |_| Ok(()),
        )
    }

    fn query_text(&self, query: &str) -> Result<Vec<Vec<Option<String>>>, SessionError> {
        self.call(
            QUERY_TEXT,
            |keywords| keywords.set_item(QUERY, query),
            |answer| answer.extract(),
        )
    }

    fn query_named(&self, query: &str) -> Result<SqlRows, SessionError> {
        let (columns, rows) = self.call(
            QUERY_NAMED,
            |keywords| keywords.set_item(QUERY, query),
            |answer| answer.extract::<(Vec<String>, Vec<Vec<Option<String>>>)>(),
        )?;
        Ok(SqlRows { columns, rows })
    }

    fn execute_bound(&self, statement: &str, parameters: &[String]) -> Result<(), SessionError> {
        self.keyword_call(
            EXECUTE_BOUND,
            ((STATEMENT, statement), (PARAMETERS, parameters)),
            |_| Ok(()),
        )
    }

    fn write_rows(
        &self,
        statement: &str,
        parameters: &[(String, String)],
    ) -> Result<u64, SessionError> {
        self.keyword_call(
            WRITE_ROWS,
            ((STATEMENT, statement), (PARAMETERS, parameters)),
            |answer| answer.extract(),
        )
    }

    fn bigquery_job(&self, job: &serde_json::Value) -> Result<serde_json::Value, SessionError> {
        let text: String = self.call(
            BIGQUERY_JOB,
            |keywords| keywords.set_item(JOB, job.to_string()),
            |answer| answer.extract(),
        )?;
        serde_json::from_str(&text).map_err(|error| SessionError::new(error.to_string()))
    }

    fn bigquery_table(&self, table: &TableName) -> Result<Option<serde_json::Value>, SessionError> {
        let name = (
            table.database.clone(),
            table.schema.clone(),
            table.table.clone(),
        );
        let text: Option<String> = self.call(
            BIGQUERY_TABLE,
            |keywords| keywords.set_item(TABLE, name),
            |answer| answer.extract(),
        )?;
        text.map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(|error| SessionError::new(error.to_string()))
    }

    fn copy_in(&self, statement: &str, data: &[u8]) -> Result<(), SessionError> {
        self.keyword_call(COPY_IN, ((STATEMENT, statement), (DATA, data)), |_| Ok(()))
    }

    fn load_parquet(&self, table: &TableName, file: &Path) -> Result<(), SessionError> {
        let name = (
            table.database.clone(),
            table.schema.clone(),
            table.table.clone(),
        );
        let file = file.to_string_lossy().into_owned();
        self.call(
            LOAD_PARQUET,
            |keywords| {
                keywords.set_item(TABLE, name)?;
                keywords.set_item(FILE, file)
            },
            |_| Ok(()),
        )
    }

    fn stage_files(&self, stage_path: &str, into: &Path) -> Result<(), SessionError> {
        self.folder_call(STAGE_FILES, (STAGE, stage_path), into, |_| Ok(()))
    }

    fn query_arrow(&self, query: &str, into: &Path) -> Result<Option<u64>, SessionError> {
        self.folder_call(QUERY_ARROW, (QUERY, query), into, |answer| answer.extract())
    }

    fn remove_volume_directory(&self, path: &str) -> Result<(), SessionError> {
        self.call(
            REMOVE_VOLUME_DIRECTORY,
            |keywords| keywords.set_item(PATH, path),
            |_| Ok(()),
        )
    }
}

impl Drop for PythonSession {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            close_on_own_thread(session, &self.closes);
        }
    }
}
