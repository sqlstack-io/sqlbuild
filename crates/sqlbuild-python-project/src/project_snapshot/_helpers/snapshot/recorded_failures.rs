//! What a worker reports of a failed node, read from the node result's failure record.

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyRef, PyResult};
use sqlbuild_python_base::node_failures::models::PythonFailureRecord;

/// A failed node's error code, phase and message, from the failure record every failed result carries.
pub(crate) fn recorded_failure(
    result: &Bound<'_, PyAny>,
    key: &str,
) -> PyResult<(Option<String>, Option<String>, Option<String>)> {
    let record = result
        .getattr_opt("failure")?
        .filter(|value| !value.is_none())
        .ok_or_else(|| {
            PyRuntimeError::new_err(format!(
                "internal error: node {key} finished failed without a failure record"
            ))
        })?;
    let record: PyRef<'_, PythonFailureRecord> = record.extract()?;
    let message: String = record
        .detail
        .clone()
        .unwrap_or_else(|| record.reason.clone());
    Ok((record.code.clone(), record.phase.clone(), Some(message)))
}
