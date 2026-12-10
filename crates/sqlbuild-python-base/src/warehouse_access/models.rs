//! Public records of warehouse access.

use crate::boundary::main::imported::imported;
use crate::records::main::fields::field::field;
use crate::warehouse_access::_helpers::sqlite_connection::database_error;
use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyIndexError;
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::Bound;
use pyo3::prelude::Py;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyAnyMethods;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;
use pyo3::prelude::pyclass;
use pyo3::prelude::pymethods;
use pyo3::types::PyBytes;
use pyo3::types::PyDict;
use pyo3::types::PyDictMethods;
use rusqlite::Connection;
use rusqlite::OpenFlags;
use rusqlite::params_from_iter;
use rusqlite::types::Value;
use sqlbuild_core::execution_graph::main::because_of::because_of;
use sqlbuild_core::execution_graph::main::verdict::verdict;
use sqlbuild_core::execution_graph::models::{
    ExecutionGraph, Outcome, Outcomes, SkipCause, Verdict,
};
use sqlbuild_orchestration::group_outcomes::main::standing_seeds::standing_seeds;
use sqlbuild_orchestration::group_outcomes::models::{HeldBackNode, KeptRoots, UpstreamOutcome};
use sqlbuild_state::execution_history::constants::MEMORY_PATH;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;

#[pyclass(frozen, module = "sqlbuild._native", name = "_HistorySqliteConnection")]
#[derive(Debug)]
pub struct SqliteConnection {
    pub(crate) connection: Mutex<Option<Connection>>,
}

impl SqliteConnection {
    /// Open literal filenames, using absolute paths because bundled SQLite enables URI handling globally.
    pub fn open(py: Python<'_>, path: &str) -> PyResult<Self> {
        let flags = OpenFlags::default() & !OpenFlags::SQLITE_OPEN_URI;
        let database: PathBuf = if path == MEMORY_PATH {
            PathBuf::from(path)
        } else {
            std::env::current_dir()?.join(path)
        };
        let connection = py
            .detach(|| Connection::open_with_flags(database, flags))
            .map_err(|error| database_error(py, error))?;
        Ok(Self {
            connection: Mutex::new(Some(connection)),
        })
    }

    pub(crate) fn with_connection<T: Send>(
        &self,
        py: Python<'_>,
        body: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send,
    ) -> PyResult<T> {
        let result = py.detach(|| {
            let guard = self
                .connection
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guard.as_ref().map(body)
        });
        match result {
            Some(result) => result.map_err(|error| database_error(py, error)),
            None => Err(pyo3::prelude::PyErr::from_value(
                imported(py, "sqlite3", "ProgrammingError")?
                    .call1(("Cannot operate on a closed database.",))?,
            )),
        }
    }

    pub fn execute_native(
        &self,
        py: Python<'_>,
        sql: &str,
        params: &[Value],
    ) -> PyResult<SqliteCursor> {
        self.with_connection(py, |connection| {
            let mut statement = connection.prepare_cached(sql)?;
            let columns = Arc::new(
                statement
                    .column_names()
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            );
            let count: usize = statement.column_count();
            let mut cursor = statement.query(params_from_iter(params))?;
            let mut rows: VecDeque<SqliteRow> = VecDeque::new();
            while let Some(row) = cursor.next()? {
                rows.push_back(SqliteRow {
                    columns: Arc::clone(&columns),
                    values: (0..count)
                        .map(|index| row.get(index))
                        .collect::<rusqlite::Result<_>>()?,
                });
            }
            Ok(SqliteCursor {
                rows: Mutex::new(rows),
                last_row_id: connection.last_insert_rowid(),
            })
        })
    }
}

#[pymethods]
impl SqliteConnection {
    #[pyo3(signature = (sql, parameters = None))]
    pub(crate) fn execute(
        &self,
        py: Python<'_>,
        sql: &str,
        parameters: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<SqliteCursor> {
        let mut params: Vec<Value> = Vec::new();
        if let Some(parameters) = parameters {
            for value in parameters.try_iter()? {
                let value = value?;
                params.push(if value.is_none() {
                    Value::Null
                } else if let Ok(value) = value.extract::<i64>() {
                    Value::Integer(value)
                } else {
                    Value::Text(value.extract()?)
                });
            }
        }
        self.execute_native(py, sql, &params)
    }

    pub(crate) fn executemany(
        &self,
        py: Python<'_>,
        sql: &str,
        parameters: &Bound<'_, PyAny>,
    ) -> PyResult<SqliteCursor> {
        let mut result = SqliteCursor {
            rows: Mutex::default(),
            last_row_id: 0,
        };
        for row in parameters.try_iter()? {
            result = self.execute(py, sql, Some(&row?))?;
        }
        Ok(result)
    }

    #[getter]
    pub fn in_transaction(&self, py: Python<'_>) -> PyResult<bool> {
        self.with_connection(py, |connection| Ok(!connection.is_autocommit()))
    }

    pub fn close(&self, py: Python<'_>) -> PyResult<()> {
        py.detach(|| {
            self.connection
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
        });
        Ok(())
    }
}

#[pyclass(frozen, module = "sqlbuild._native", name = "_HistorySqliteRow")]
#[derive(Debug)]
pub struct SqliteRow {
    pub columns: Arc<Vec<String>>,
    pub values: Vec<Value>,
}

impl SqliteRow {
    pub fn value<'py>(&self, py: Python<'py>, index: usize) -> PyResult<Bound<'py, PyAny>> {
        match self.values.get(index) {
            Some(Value::Null) => Ok(py.None().into_bound(py)),
            Some(Value::Integer(value)) => value.into_bound_py_any(py),
            Some(Value::Real(value)) => value.into_bound_py_any(py),
            Some(Value::Text(value)) => value.into_bound_py_any(py),
            Some(Value::Blob(value)) => Ok(PyBytes::new(py, value).into_any()),
            None => Err(PyIndexError::new_err("tuple index out of range")),
        }
    }

    pub fn column<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let index: usize = self
            .columns
            .iter()
            .position(|column| column.eq_ignore_ascii_case(name))
            .ok_or_else(|| PyIndexError::new_err("No item with that key"))?;
        self.value(py, index)
    }
}

#[pymethods]
impl SqliteRow {
    pub(crate) fn __getitem__<'py>(&self, key: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        if let Ok(index) = key.extract::<isize>() {
            let index = if index < 0 {
                self.values.len().checked_add_signed(index)
            } else {
                Some(index as usize)
            };
            return self.value(key.py(), index.unwrap_or(usize::MAX));
        }
        if let Ok(name) = key.extract::<String>() {
            return self.column(key.py(), &name);
        }
        Err(PyTypeError::new_err("Index must be int or string"))
    }
}

#[pyclass(frozen, module = "sqlbuild._native", name = "_HistorySqliteCursor")]
#[derive(Debug)]
pub struct SqliteCursor {
    pub rows: Mutex<VecDeque<SqliteRow>>,
    pub last_row_id: i64,
}

impl SqliteCursor {
    pub fn next_row(&self) -> Option<SqliteRow> {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }
}

#[pymethods]
impl SqliteCursor {
    pub(crate) fn __iter__(slf: Bound<'_, Self>) -> Bound<'_, Self> {
        slf
    }

    pub(crate) fn __next__(&self) -> Option<SqliteRow> {
        self.next_row()
    }

    pub(crate) fn fetchone(&self) -> Option<SqliteRow> {
        self.next_row()
    }

    pub(crate) fn fetchall(&self) -> Vec<SqliteRow> {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
            .collect()
    }

    #[getter]
    pub(crate) fn lastrowid(&self) -> i64 {
        self.last_row_id
    }
}

/// Where the skip of a node that does not run started, as its skip event records it.
#[pyclass(frozen, get_all, module = "sqlbuild._native")]
#[derive(Debug)]
pub struct SkipOrigin {
    /// The node the skip started from, by graph id such as `model:orders`.
    pub root: String,
    /// The job of the upstream member that root belongs to; none for a node of this build.
    pub job_key: Option<String>,
    /// Whether the root failed rather than was not run.
    pub failed: bool,
    /// The direct upstream the node read its verdict from; none when the node is the root.
    pub because_of: Option<String>,
}

/// What the nodes a build keeps last produced: whether it still stands, so that a soft skip of a node lets its readers run, and where the skip each was kept for started. A load stands while the warehouse holds its source's relation, each read once when first needed; any other node's output stands.
#[derive(Debug, Default)]
pub struct KeptOutputs {
    /// The adapter, its connection config and the plan's sources by name; none for a command without a plan, which takes every load's relation as missing.
    warehouse: Option<(Py<PyAny>, Py<PyAny>, Py<PyDict>)>,
    known: Mutex<HashMap<String, bool>>,
    roots: Mutex<KeptRoots>,
    /// The upstream member job a node's skip or keep traces to, by the graph id of the held, kept or seeded node; none for one this build decided.
    jobs: Mutex<HashMap<String, String>>,
}

impl KeptOutputs {
    /// Read the sources of `plan` through `adapter`, connecting with `connection_config`.
    pub fn new(
        plan: &Bound<'_, PyAny>,
        (adapter, connection_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    ) -> PyResult<Self> {
        let sources: Bound<'_, PyDict> = field(plan, "source_map")?.cast_into()?;
        Ok(Self {
            warehouse: Some((
                adapter.clone().unbind(),
                connection_config.clone().unbind(),
                sources.unbind(),
            )),
            known: Mutex::new(HashMap::new()),
            roots: Mutex::default(),
            jobs: Mutex::default(),
        })
    }

    /// `outcome` of the node `id` as a build records it: a kept one whose output no longer stands is not run.
    pub fn recorded(&self, id: &str, outcome: Outcome) -> PyResult<Outcome> {
        Ok(match outcome {
            Outcome::Kept if !self.stands(id)? => Outcome::NotRun,
            other => other,
        })
    }

    /// The `upstream` seeds outside `selected` a member's build records, noting where the skip each kept one stands for started.
    pub fn seeds(
        &self,
        upstream: &[UpstreamOutcome],
        selected: &BTreeSet<String>,
    ) -> PyResult<Vec<UpstreamOutcome>> {
        let (seeds, roots) = standing_seeds(upstream, selected, |id| self.stands(id))?;
        *self.roots.lock().unwrap_or_else(PoisonError::into_inner) = roots;
        *self.jobs.lock().unwrap_or_else(PoisonError::into_inner) = seeds
            .iter()
            .filter_map(|seed| Some((seed.node_key.clone(), seed.root.as_ref()?.job_key.clone()?)))
            .collect();
        Ok(seeds)
    }

    /// Note the member job of the root each node the seeds hold back traces to.
    pub fn held(&self, held: &[HeldBackNode]) {
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(
                held.iter()
                    .filter_map(|node| Some((node.node_key.clone(), node.root.job_key.clone()?))),
            );
    }

    /// The upstream member job the skip or keep of the node `id` traces to; none for one this build decided.
    fn job(&self, id: &str) -> Option<String> {
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
    }

    /// How the node `id`, which a build doesn't run, ends under `verdict`: kept, noting where the skip it keeps for started, or not run.
    pub fn ended(&self, id: &str, verdict: &Verdict) -> Outcome {
        let Verdict::Keep { root } = verdict else {
            return Outcome::NotRun;
        };
        if let Some(job) = self.job(root) {
            self.jobs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id.to_owned(), job);
        }
        self.roots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keep(id, root);
        Outcome::Kept
    }

    /// Where the skip of `node` in `graph`, given `outcomes`, started; none when it runs.
    pub fn origin(
        &self,
        graph: &ExecutionGraph,
        outcomes: &Outcomes,
        node: &str,
    ) -> Option<SkipOrigin> {
        let raw: Verdict = verdict(graph, outcomes, node);
        let job_key: Option<String> = self.job(node).or_else(|| match &raw {
            Verdict::Keep { root } => self.job(root),
            _ => None,
        });
        let (root, failed) = match self.name(raw) {
            Verdict::Run => return None,
            Verdict::Skip { root, cause } => (root, cause == SkipCause::Failed),
            Verdict::Keep { root } => (root, false),
        };
        Some(SkipOrigin {
            job_key,
            root,
            failed,
            because_of: because_of(graph, outcomes, node),
        })
    }

    /// `verdict`, a kept one naming where the skip it keeps for started.
    pub fn name(&self, verdict: Verdict) -> Verdict {
        self.roots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .name(verdict)
    }

    /// Whether what the node `id`, a graph id such as `source:orders`, last produced still stands; a loader, or a source the plan doesn't name, has no relation to ask about.
    pub fn stands(&self, id: &str) -> PyResult<bool> {
        let (Some(("source", name)), Some(warehouse)) = (id.split_once(':'), &self.warehouse)
        else {
            return Ok(!id.starts_with("source:") && !id.starts_with("loader:"));
        };
        if let Some(&known) = self
            .known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
        {
            return Ok(known);
        }
        let found: bool = Python::attach(|py| match warehouse.2.bind(py).get_item(name)? {
            Some(entry) => Self::relation_exists(py, warehouse, &entry),
            None => Ok(false),
        })?;
        self.known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(name.to_owned(), found);
        Ok(found)
    }

    /// Whether the warehouse holds the relation of the source `entry`, asked through a connection of its own.
    fn relation_exists(
        py: Python<'_>,
        (adapter, connection_config, _): &(Py<PyAny>, Py<PyAny>, Py<PyDict>),
        entry: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        let table: Bound<'_, PyAny> = field(entry, "table")?;
        let kwargs: Bound<'_, PyDict> = PyDict::new(py);
        kwargs.set_item("database", field(entry, "database")?)?;
        kwargs.set_item("schema", field(entry, "schema")?)?;
        kwargs.set_item(
            "name",
            if table.is_truthy()? {
                table
            } else {
                field(entry, "name")?
            },
        )?;
        let adapter: &Bound<'_, PyAny> = adapter.bind(py);
        let connection: Bound<'_, PyAny> =
            adapter.call_method1("connect", (connection_config.bind(py),))?;
        kwargs.set_item("connection", &connection)?;
        let found = adapter.call_method("relation_exists", (), Some(&kwargs));
        let closed = adapter.call_method1("close", (connection,));
        let found: bool = found?.is_truthy()?;
        closed?;
        Ok(found)
    }
}
