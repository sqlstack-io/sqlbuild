//! Telling resolution failures apart and reading their messages.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};

use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

/// Whether `error` is a `CompileInputError` or a `CliUserError`, the failures resolution reports.
pub(crate) fn expected_resolution_error(py: Python<'_>, error: &PyErr) -> PyResult<bool> {
    Ok(error.is_instance(py, &error_class(py, ErrorId::CliUser)?)
        || error.is_instance(py, &error_class(py, ErrorId::CompileInput)?))
}

/// The message a resolution error shows: `CliUserError.message`, else `str(error)`.
pub(crate) fn resolution_message(py: Python<'_>, error: &PyErr) -> PyResult<String> {
    let value: Bound<'_, PyAny> = error.value(py).clone().into_any();
    if error.is_instance(py, &error_class(py, ErrorId::CliUser)?) {
        return native_field(&value, "message")?.str()?.extract();
    }
    value.str()?.extract()
}
