//! Calling the Python stages the native driver still runs: imports, keyword calls and `with`.

use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyDictMethods};

use crate::native_host::models::ObjectCache;

/// Standard-library modules whose attributes tests and users never replace, so lookups are kept.
const STABLE_MODULES: &[&str] = &[
    "builtins",
    "collections.abc",
    "dataclasses",
    "decimal",
    "enum",
    "functools",
    "hashlib",
    "itertools",
    "json",
    "math",
    "operator",
    "pathlib",
    "re",
    "uuid",
];

/// `imported` attributes of `STABLE_MODULES`, looked up once.
static IMPORTED: ObjectCache<(String, String)> = ObjectCache::new();

/// `module.name`, imported.
pub(crate) fn imported<'py>(
    py: Python<'py>,
    module: &str,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    if !STABLE_MODULES.contains(&module) {
        return py.import(module)?.getattr(name);
    }
    IMPORTED.get(py, (module.to_owned(), name.to_owned()), || {
        py.import(module)?.getattr(name)
    })
}

/// Keyword arguments built from `(name, value)` pairs, in order.
pub(crate) fn keywords<'py>(
    py: Python<'py>,
    pairs: &[(&str, Bound<'py, PyAny>)],
) -> PyResult<Bound<'py, PyDict>> {
    let arguments: Bound<'py, PyDict> = PyDict::new(py);
    for (name, value) in pairs {
        arguments.set_item(*name, value)?;
    }
    Ok(arguments)
}

/// `callable(**pairs)`.
pub(crate) fn call_with<'py>(
    callable: &Bound<'py, PyAny>,
    pairs: &[(&str, Bound<'py, PyAny>)],
) -> PyResult<Bound<'py, PyAny>> {
    callable.call((), Some(&keywords(callable.py(), pairs)?))
}

/// Run `body` inside `with manager as entered:`; managers here never suppress exceptions.
pub(crate) fn within<'py, T>(
    manager: &Bound<'py, PyAny>,
    body: impl FnOnce(&Bound<'py, PyAny>) -> PyResult<T>,
) -> PyResult<T> {
    let py: Python<'py> = manager.py();
    let entered: Bound<'py, PyAny> = manager.call_method0("__enter__")?;
    match body(&entered) {
        Ok(value) => {
            manager.call_method1("__exit__", (py.None(), py.None(), py.None()))?;
            Ok(value)
        }
        Err(error) => {
            manager.call_method1(
                "__exit__",
                (error.get_type(py), error.value(py), error.traceback(py)),
            )?;
            Err(error)
        }
    }
}

/// The `contextvars.ContextVar(name, default=None)` kept in `cell`, created once per interpreter.
pub(crate) fn context_variable<'py>(
    py: Python<'py>,
    cell: &'static PyOnceLock<Py<PyAny>>,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    cell.get_or_try_init(py, || {
        let keywords: Bound<'_, PyDict> = PyDict::new(py);
        keywords.set_item("default", py.None())?;
        imported(py, "contextvars", "ContextVar")?
            .call((name,), Some(&keywords))
            .map(Bound::unbind)
    })
    .map(|variable| variable.bind(py).clone())
}
