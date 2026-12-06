//! The error raised when code records a node as failed without saying why.

use pyo3::create_exception;
use pyo3::exceptions::PyRuntimeError;

create_exception!(
    sqlbuild._native,
    FailureRecordError,
    PyRuntimeError,
    "Raised when a node is recorded as failed with neither a reason nor an exception."
);
