//! Retry policy validation using the host’s exception type.

use pyo3::exceptions::PyBaseException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyTuple, PyTupleMethods, PyType, PyTypeMethods};

use crate::runtime::constants::{
    BACKOFF_TOO_LOW, INITIAL_DELAY_NEGATIVE, MAX_ATTEMPTS_TOO_LOW, MAX_DELAY_NEGATIVE,
    MAX_ELAPSED_NEGATIVE, RETRY_ON_NOT_EXCEPTIONS,
};

/// Whether `value` is an exception class.
fn exception_class(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    match value.cast::<PyType>() {
        Ok(class) => class.is_subclass_of::<PyBaseException>(),
        Err(_) => Ok(false),
    }
}

/// The validated `retry_on` exception classes of a retry policy.
pub fn retry_exceptions<'py>(
    py: Python<'py>,
    get: impl Fn(&str) -> PyResult<Bound<'py, PyAny>>,
    invalid: impl Fn(&str) -> PyErr,
) -> PyResult<Bound<'py, PyTuple>> {
    let max_delay_seconds: Bound<'py, PyAny> = get("max_delay_seconds")?;
    let max_elapsed_seconds: Bound<'py, PyAny> = get("max_elapsed_seconds")?;
    if get("max_attempts")?.lt(1)? {
        return Err(invalid(MAX_ATTEMPTS_TOO_LOW));
    }
    if get("initial_delay_seconds")?.lt(0)? {
        return Err(invalid(INITIAL_DELAY_NEGATIVE));
    }
    if get("backoff_multiplier")?.lt(1)? {
        return Err(invalid(BACKOFF_TOO_LOW));
    }
    if !max_delay_seconds.is_none() && max_delay_seconds.lt(0)? {
        return Err(invalid(MAX_DELAY_NEGATIVE));
    }
    if !max_elapsed_seconds.is_none() && max_elapsed_seconds.lt(0)? {
        return Err(invalid(MAX_ELAPSED_NEGATIVE));
    }
    let retry_on: Bound<'py, PyAny> = get("retry_on")?;
    if exception_class(&retry_on)? {
        return PyTuple::new(py, [retry_on]);
    }
    let classes: Bound<'py, PyTuple> = PyTuple::new(
        py,
        retry_on
            .try_iter()?
            .collect::<PyResult<Vec<Bound<'py, PyAny>>>>()?,
    )?;
    for class in classes.iter() {
        if !exception_class(&class)? {
            return Err(invalid(RETRY_ON_NOT_EXCEPTIONS));
        }
    }
    Ok(classes)
}
