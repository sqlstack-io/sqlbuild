//! Why a worker stopped without a result its control server could record.

use pyo3::create_exception;
use pyo3::exceptions::PyRuntimeError;

create_exception!(
    sqlbuild._native,
    ControlServerLost,
    PyRuntimeError,
    "The run process's control server stayed unreachable past its grace period, or refused the run's changes, so the run process stopped."
);
