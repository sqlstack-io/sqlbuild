//! Python-node authoring checks: retry policies, audit cases and hook reads, in Python's operators.

use dagnet_python::runtime::main::retry_exceptions::retry_exceptions;
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyTypeMethods;
use pyo3::types::{PyDict, PyDictMethods, PyInt, PyMemoryView, PyString, PyStringMethods, PyTuple};
use sqlbuild_core::identifier_text::main::is_lowercase_identifier::is_lowercase_identifier;
use sqlbuild_host::entries::models::{FacadeHost, UserCodeHost};
use sqlbuild_model_config::header_metadata::main::json_meta_problem::json_meta_problem;
use sqlbuild_python_base::native_host::main::host_error::host_error;

use crate::model_config::models::PyNode;
use sqlbuild_python_base::boundary::models::Request;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;

const AUDIT_CASE_NAME_INVALID: &str = "AuditCase name must be a non-empty lowercase identifier \
                                       using letters, numbers, and underscores";
const AUDIT_CASE_DEFINITION_EMPTY: &str = "AuditCase definition must be non-empty";
const AUDIT_CASE_MINIMUM_SAMPLES: &str = "AuditCase minimum_samples must be a non-negative integer";
const AUDIT_CASE_EVIDENCE_LIMIT: &str = "AuditCase evidence_limit must be a non-negative integer";
const BYTES_NAME_ERROR: &str = "cannot use a string pattern on a bytes-like object";
const HOOK_READS_INVALID: &str =
    "@hook(reads=...) accepts model(...), source(...), and seed(...) references only; got ";

/// `SharedInputError(message)`.
fn shared_input_error(py: Python<'_>, message: &str) -> PyErr {
    host_error(py, FacadeHost::SharedInputError, message)
}

/// The validated `retry_on` exception classes of a retry policy.
#[pyfunction]
#[pyo3(signature = (**request))]
pub(crate) fn retry_policy_exceptions<'py>(
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let request: Request<'_, 'py> = Request::new("retry_policy_exceptions", request)?;
    retry_exceptions(
        request.py(),
        |key| request.get(key),
        |msg| shared_input_error(request.py(), msg),
    )
}

/// The `re.fullmatch` failure for a name that is not a string.
fn name_type_error(name: &Bound<'_, PyAny>) -> PyResult<PyErr> {
    match PyMemoryView::from(name) {
        Ok(_) => return Ok(PyTypeError::new_err(BYTES_NAME_ERROR)),
        Err(error) if error.is_instance_of::<PyTypeError>(name.py()) => {}
        Err(error) => return Err(error),
    }
    Ok(PyTypeError::new_err(format!(
        "expected string or bytes-like object, got '{}'",
        name.get_type().name()?
    )))
}

/// Whether an optional count is absent or a non-negative integer other than a boolean.
fn valid_count(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    if value.is_none() {
        return Ok(true);
    }
    if !value.is_instance_of::<PyInt>() || value.is_instance_of::<pyo3::types::PyBool>() {
        return Ok(false);
    }
    Ok(!value.lt(0)?)
}

/// Reject an audit case without a lowercase name, a definition, valid counts, or JSON meta.
#[pyfunction]
#[pyo3(signature = (**request))]
pub(crate) fn validate_audit_case(request: Option<&Bound<'_, PyDict>>) -> Result<(), PyErr> {
    let request = Request::new("validate_audit_case", request)?;
    let py: Python<'_> = request.py();
    let name: &Bound<'_, PyAny> = &request.get("name")?;
    let definition: &Bound<'_, PyAny> = &request.get("definition")?;
    let minimum_samples: &Bound<'_, PyAny> = &request.get("minimum_samples")?;
    let evidence_limit: &Bound<'_, PyAny> = &request.get("evidence_limit")?;
    let meta: Option<Bound<'_, PyAny>> = request.optional("meta")?;
    let Ok(text) = name.cast::<PyString>() else {
        return Err(name_type_error(name)?);
    };
    if !is_lowercase_identifier(&text.to_string_lossy()) {
        return Err(shared_input_error(py, AUDIT_CASE_NAME_INVALID));
    }
    if !definition.call_method0("strip")?.is_truthy()? {
        return Err(shared_input_error(py, AUDIT_CASE_DEFINITION_EMPTY));
    }
    if !valid_count(minimum_samples)? {
        return Err(shared_input_error(py, AUDIT_CASE_MINIMUM_SAMPLES));
    }
    if !valid_count(evidence_limit)? {
        return Err(shared_input_error(py, AUDIT_CASE_EVIDENCE_LIMIT));
    }
    if let Some(meta) = meta.as_ref().filter(|meta| !meta.is_none())
        && let Some(problem) = json_meta_problem(&PyNode(meta.clone()))
    {
        let message: String = format!("AuditCase '{text}' meta {problem}");
        return Err(shared_input_error(py, &message));
    }
    Ok(())
}

/// `@hook(reads=...)` references in first-seen order; a leading invalid `None` is tolerated.
#[pyfunction]
pub(crate) fn normalize_hook_reads<'py>(
    value: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let py: Python<'py> = value.py();
    let reference: Bound<'py, PyAny> = host_entry(py, UserCodeHost::SqlResourceRef)?;
    let reads: Vec<Bound<'py, PyAny>> = if value.is_instance(&reference)? {
        vec![value.clone()]
    } else {
        value.try_iter()?.collect::<PyResult<_>>()?
    };
    for item in &reads {
        if !item.is_instance(&reference)? {
            if item.is_none() {
                break;
            }
            let message: String = format!("{HOOK_READS_INVALID}{}", item.get_type().name()?);
            return Err(shared_input_error(py, &message));
        }
    }
    let distinct: Bound<'py, PyDict> = PyDict::new(py);
    let mut ordered: Vec<Bound<'py, PyAny>> = Vec::new();
    for item in reads {
        if !item.is_instance(&reference)? {
            continue;
        }
        if !distinct.contains(&item)? {
            distinct.set_item(&item, py.None())?;
            ordered.push(item);
        }
    }
    PyTuple::new(py, ordered)
}
