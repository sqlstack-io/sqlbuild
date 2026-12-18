//! Public records of native host.

use crate::native_host::_helpers::dialect::syntax;
use crate::native_host::_helpers::host;
use crate::native_host::_helpers::interrupt::INTERRUPTED;
use crate::native_host::_helpers::interrupt::SIGINT;
use crate::native_host::_helpers::interrupt::restore_signal_handler;
use crate::native_host::constants::CONVERTED_DIALECT;
use crate::native_host::types::Syntax;
use crate::native_host::types::WakeupSocket;
use pyo3::exceptions::PyAttributeError;
use pyo3::exceptions::PyKeyboardInterrupt;
use pyo3::prelude::Bound;
use pyo3::prelude::Py;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyAnyMethods;
use pyo3::prelude::PyErr;
use pyo3::prelude::PyModule;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;
use pyo3::prelude::pyclass;
use pyo3::prelude::pymethods;
use pyo3::sync::PyOnceLock;
use pyo3::types::PyCFunction;
use pyo3::types::PyDict;
use pyo3::types::PyDictMethods;
use pyo3::types::PyTuple;
use sqlbuild_model_config::header_metadata::models::DynamicFamily;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Mutex, OnceLock};

/// Hook entries and the declarations used to expand them, shared by the project views.
#[derive(Debug)]
pub struct RunHookProjection {
    pub entries: Py<PyDict>,
    pub usages: Py<PyTuple>,
}

/// Factory results, source locations and the cached public audit tuple are Python-owned edges.
pub struct AuditProjection {
    pub custom: Option<Vec<Py<PyAny>>>,
    pub generated: Vec<Py<PyAny>>,
    pub location: Py<PyAny>,
    pub records: PyOnceLock<Py<PyTuple>>,
}

/// A supplied constructor and its public family records; native callers retain the family specs.
pub struct FamilyProjection {
    pub(crate) class: Py<PyAny>,
    pub custom: bool,
    pub(crate) records: PyOnceLock<Py<PyTuple>>,
}

impl FamilyProjection {
    pub fn new(class: &Bound<'_, PyAny>, custom: bool) -> Self {
        Self {
            class: class.clone().unbind(),
            custom,
            records: PyOnceLock::new(),
        }
    }

    pub fn project<'py>(
        &self,
        py: Python<'py>,
        specs: &[DynamicFamily],
    ) -> PyResult<Bound<'py, PyTuple>> {
        self.records
            .get_or_try_init(py, || {
                let mut records: Vec<Bound<'_, PyAny>> = Vec::with_capacity(specs.len());
                for family in specs {
                    let fields = PyDict::new(py);
                    fields.set_item("name", &family.name)?;
                    fields.set_item("pivot_column", &family.pivot_column)?;
                    fields.set_item("value_column", &family.value_column)?;
                    fields.set_item("aggregate", &family.aggregate)?;
                    fields.set_item("type", &family.data_type)?;
                    fields.set_item("name_pattern", &family.name_pattern)?;
                    records.push(self.class.bind(py).call((), Some(&fields))?);
                }
                PyTuple::new(py, records).map(Bound::unbind)
            })
            .map(|value| value.bind(py).clone())
    }
}

/// The previous Python handler and the command's replacement, restored on every exit path.
#[derive(Debug)]
pub struct InterruptHandler {
    pub(crate) previous: Py<PyAny>,
    pub(crate) installed: Py<PyAny>,
}

impl InterruptHandler {
    /// Capture only Python's default main-thread handler; leave embedding applications' handlers alone.
    pub fn install(py: Python<'_>) -> PyResult<Option<Self>> {
        let threading = py.import("threading")?;
        if !threading
            .call_method0("current_thread")?
            .is(threading.call_method0("main_thread")?)
        {
            return Ok(None);
        }
        let signal = py.import("signal")?;
        let previous = signal.call_method1("getsignal", (SIGINT,))?;
        if !previous.is(signal.getattr("default_int_handler")?) {
            return Ok(None);
        }
        let installed = PyCFunction::new_closure(
            py,
            None,
            None,
            |_: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| -> PyResult<()> {
                INTERRUPTED.set(true);
                Err(PyKeyboardInterrupt::new_err(()))
            },
        )?;
        INTERRUPTED.set(false);
        signal.call_method1("signal", (SIGINT, &installed))?;
        Ok(Some(Self {
            previous: previous.unbind(),
            installed: installed.into_any().unbind(),
        }))
    }
}

impl Drop for InterruptHandler {
    fn drop(&mut self) {
        Python::attach(|py| {
            drop(restore_signal_handler(
                py,
                SIGINT,
                (&self.installed, &self.previous),
            ));
        });
        INTERRUPTED.set(false);
    }
}

/// A command's handler on an otherwise unused signal that raises the command's error, so another thread can interrupt the main thread while SIGINT is ignored, without changing how SIGINT is handled.
#[derive(Debug)]
pub struct WakeHandler {
    pub signal: i64,
    pub(crate) previous: Py<PyAny>,
    pub(crate) installed: Py<PyAny>,
}

impl WakeHandler {
    /// The signal that interrupts the main thread: SIGINT where Python handles it, else the signal of a wake handler raising `error`, installed here; `None` when neither is available.
    pub fn interrupting_signal(
        py: Python<'_>,
        error: fn() -> PyErr,
    ) -> PyResult<(Option<i64>, Option<Self>)> {
        let signal = py.import("signal")?;
        if signal.call_method1("getsignal", (SIGINT,))?.is_callable() {
            return Ok((Some(SIGINT), None));
        }
        let wake: Option<Self> = Self::install(py, error)?;
        Ok((wake.as_ref().map(|wake| wake.signal), wake))
    }

    /// Install the handler on SIGRTMIN, or SIGUSR2 where there is none, while that signal takes its default action.
    fn install(py: Python<'_>, error: fn() -> PyErr) -> PyResult<Option<Self>> {
        let signal = py.import("signal")?;
        let name: &str = if signal.hasattr("SIGRTMIN")? {
            "SIGRTMIN"
        } else if signal.hasattr("SIGUSR2")? {
            "SIGUSR2"
        } else {
            return Ok(None);
        };
        let number: i64 = signal.getattr(name)?.extract()?;
        let previous = signal.call_method1("getsignal", (number,))?;
        if !previous.is(signal.getattr("SIG_DFL")?) {
            return Ok(None);
        }
        let installed = PyCFunction::new_closure(
            py,
            None,
            None,
            move |_: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| -> PyResult<()> {
                Err(error())
            },
        )?;
        signal.call_method1("signal", (number, &installed))?;
        Ok(Some(Self {
            signal: number,
            previous: previous.unbind(),
            installed: installed.into_any().unbind(),
        }))
    }
}

impl Drop for WakeHandler {
    /// Restore the previous handler. A wake still pending raises on the first attempt and is consumed, so the second attempt restores.
    fn drop(&mut self) {
        Python::attach(|py| {
            let handlers = (&self.installed, &self.previous);
            drop(
                restore_signal_handler(py, self.signal, handlers)
                    .or_else(|_pending| restore_signal_handler(py, self.signal, handlers)),
            );
        });
    }
}

impl std::fmt::Debug for AuditProjection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AuditProjection")
            .field("custom", &self.custom)
            .field("generated", &self.generated)
            .field("location", &self.location)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for FamilyProjection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FamilyProjection")
            .field("class", &self.class)
            .field("custom", &self.custom)
            .finish_non_exhaustive()
    }
}

/// The adapter's SQL syntax for a plan; anything that would reach the warehouse is refused.
#[pyclass(frozen, module = "sqlbuild._native", name = "Dialect")]
#[derive(Debug)]
pub struct Dialect {
    adapter: Py<PyAny>,
    /// Whether its plans run in the local DuckDB after conversion, not on the warehouse.
    local: bool,
}

impl Dialect {
    /// The dialect of `adapter`.
    pub fn of<'py>(adapter: &Bound<'py, PyAny>) -> PyResult<Bound<'py, Dialect>> {
        Bound::new(
            adapter.py(),
            Dialect {
                adapter: adapter.clone().unbind(),
                local: false,
            },
        )
    }

    /// `adapter`'s dialect for plans converted to run in the local DuckDB; `None` if not converted.
    pub fn local_of<'py>(adapter: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, Dialect>>> {
        let dialect: Option<String> = adapter.call_method0("sql_analysis_dialect")?.extract()?;
        if dialect.as_deref() != Some(CONVERTED_DIALECT) {
            return Ok(None);
        }
        let local: Dialect = Dialect {
            adapter: adapter.clone().unbind(),
            local: true,
        };
        Ok(Some(Bound::new(adapter.py(), local)?))
    }

    /// Whether its plans run in the local DuckDB after conversion.
    #[must_use]
    pub fn local(&self) -> bool {
        self.local
    }

    /// A dialect passed as a keyword argument; an adapter or anything else is refused.
    pub fn passed(value: Bound<'_, PyAny>) -> PyResult<Bound<'_, Dialect>> {
        Ok(value.cast_into::<Dialect>()?)
    }

    /// One syntax attribute of the adapter, such as `render_qualified_name`.
    pub fn attribute<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        if !syntax(name) {
            return Err(PyAttributeError::new_err(format!(
                "a plan's SQL dialect writes SQL only; `{name}` would reach the warehouse"
            )));
        }
        self.adapter.bind(py).getattr(name)
    }
}

impl<'py> Syntax<'py> for Bound<'py, Dialect> {
    fn syntax(&self, name: &str) -> PyResult<Bound<'py, PyAny>> {
        self.get().attribute(self.py(), name)
    }

    fn syntax_value(&self, name: &str) -> PyResult<Bound<'py, PyAny>> {
        self.syntax(name)?.call0()
    }
}

#[pymethods]
impl Dialect {
    #[new]
    #[pyo3(signature = (adapter))]
    fn new(adapter: Bound<'_, PyAny>) -> Self {
        Dialect {
            adapter: adapter.unbind(),
            local: false,
        }
    }

    /// Python code handed a dialect reads the same syntax attributes; anything else is refused.
    fn __getattr__<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        self.attribute(py, name)
    }
}

/// One command's watch for Ctrl+C.
#[derive(Debug)]
pub(crate) struct InterruptWatch {
    /// The end of the socket pair Python's wakeup descriptor feeds.
    pub(crate) receiver: WakeupSocket,
    /// The end Python's wakeup descriptor writes to.
    pub(crate) sender: WakeupSocket,
    /// The sync bytes the watcher has read, and the signal it gives when it reads one.
    pub(crate) syncs: std::sync::Mutex<u64>,
    pub(crate) synced: std::sync::Condvar,
    /// The terminal's descriptor and the settings it had when the command started.
    pub(crate) terminal: Option<(i32, Py<PyAny>)>,
    /// Whether SIGTERM is stopping the command, which then ends as a termination.
    pub(crate) terminated: fn() -> bool,
    pub(crate) pressed: std::sync::atomic::AtomicBool,
    pub(crate) announced: std::sync::atomic::AtomicBool,
    /// When the watcher last made progress after the first Ctrl+C: it read a press, or took the interpreter back to act on one; `None` before any press.
    pub(crate) progressed: std::sync::Mutex<Option<std::time::Instant>>,
    /// Whether SIGUSR1 makes Python's `faulthandler` write every thread's stack to standard error while the command runs.
    pub(crate) dumps_stacks: bool,
}

impl InterruptWatch {
    /// Note that the watcher made progress; before the first press only a press counts.
    pub(crate) fn progress(&self, press: bool) {
        let mut progressed = self
            .progressed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if press || progressed.is_some() {
            *progressed = Some(std::time::Instant::now());
        }
    }

    /// How long the watcher has made no progress since the first press; `None` before any press.
    pub(crate) fn stalled(&self) -> Option<std::time::Duration> {
        self.progressed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .map(|progressed| progressed.elapsed())
    }
}

/// The Ctrl+C presses so far.
#[derive(Debug)]
pub(crate) struct InterruptPresses {
    pub(crate) count: usize,
    pub(crate) last: std::time::Instant,
    /// The adapter connects in progress at the first press.
    pub(crate) connecting: Vec<Py<PyAny>>,
    /// Whether discovered steps had threads at the first press, so their pool ends the command.
    pub(crate) stepping: bool,
}

/// A watch while its command runs.
#[derive(Debug)]
pub(crate) struct InterruptSession {
    pub(crate) watch: std::sync::Arc<InterruptWatch>,
    pub(crate) watcher: std::thread::JoinHandle<PyResult<()>>,
    pub(crate) previous_wakeup: Py<PyAny>,
    /// The stuck-process guard: dropping the sender stops its thread.
    pub(crate) stuck_guard: (std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>),
}

/// Python objects kept under a key, each looked up once.
#[derive(Debug)]
pub struct ObjectCache<K> {
    objects: OnceLock<Mutex<HashMap<K, Py<PyAny>>>>,
}

impl<K: Eq + Hash> ObjectCache<K> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            objects: OnceLock::new(),
        }
    }

    /// The object kept under `key`, from `lookup` the first time.
    pub fn get<'py>(
        &self,
        py: Python<'py>,
        key: K,
        lookup: impl FnOnce() -> PyResult<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        host::cached(py, &self.objects, key, lookup)
    }
}

impl<K: Eq + Hash> Default for ObjectCache<K> {
    fn default() -> Self {
        Self::new()
    }
}

/// What happens to Python's cyclic garbage collector after work it was paused for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterPause {
    /// Freeze the heap: the process exits soon, so collecting it would be wasted work.
    Freeze,
    /// Resume it if it ran before.
    Resume,
    /// Resume it if it ran before and collect the youngest generation now. A process that lives on, such as a location runtime between plans, may run no Python that would trigger that collection before its next piece of work.
    ResumeAndCollect,
}

impl AfterPause {
    /// Run `body` with the cyclic collector paused, as it allocates many short-lived objects beside a large long-lived project that each collection would walk again, then leave the collector as `self` says.
    pub fn paused<T>(self, py: Python<'_>, body: impl FnOnce() -> T) -> PyResult<T> {
        let gc: Bound<'_, PyModule> = py.import("gc")?;
        let running: bool = gc.call_method0("isenabled")?.is_truthy()?;
        gc.call_method0("disable")?;
        let result: T = body();
        match self {
            Self::Freeze => {
                gc.call_method0("freeze")?;
            }
            Self::Resume | Self::ResumeAndCollect if running => {
                gc.call_method0("enable")?;
                if self == Self::ResumeAndCollect {
                    gc.call_method1("collect", (0,))?;
                }
            }
            Self::Resume | Self::ResumeAndCollect => {}
        }
        Ok(result)
    }
}
