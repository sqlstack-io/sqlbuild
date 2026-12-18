//! The stable code, message and help of an expected exception-like object.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyResult};
use pyo3::pyfunction;
use pyo3::types::PyString;
use pyo3::wrap_pyfunction;

use crate::native_host::main::raised_message::raised_message;
use crate::records::main::registry::add_functions::add_functions;

/// Return a stable code from an expected exception-like object; a missing, `None` or blank `code` falls back.
#[pyfunction]
#[pyo3(signature = (*, error, fallback_code))]
fn error_code(error: &Bound<'_, PyAny>, fallback_code: &Bound<'_, PyAny>) -> PyResult<String> {
    let own: Option<String> = match error.getattr_opt("code")? {
        Some(code) if !code.is_none() => Some(code.str()?.to_string()),
        _ => None,
    };
    match own.filter(|code| !code.trim().is_empty()) {
        Some(code) => Ok(code),
        None => Ok(fallback_code.str()?.to_string()),
    }
}

/// Return expected-error help text when present.
#[pyfunction]
fn error_help<'py>(error: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyAny>>> {
    Ok(error
        .getattr_opt("help")?
        .filter(|help| help.is_instance_of::<PyString>()))
}

/// Return a stable message from an expected exception-like object.
#[pyfunction]
fn error_message(error: &Bound<'_, PyAny>) -> PyResult<String> {
    raised_message(error)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(error_code, module)?,
            wrap_pyfunction!(error_help, module)?,
            wrap_pyfunction!(error_message, module)?,
        ],
    )?;
    Ok(())
}
