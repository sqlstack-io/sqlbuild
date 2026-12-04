//! `logging.getLogger(name)`, looked up once per process.

use crate::native_host::_helpers::host;
use pyo3::prelude::Bound;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;

/// `logging.getLogger(name)`, looked up once so no later call takes logging's module lock.
#[inline]
pub fn logging_logger<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    host::logging_logger(py, name)
}
