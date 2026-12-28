//! An input error from planning SQL tests, as the test-phase error diagnostic it reports.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::types::{ErrorId, RecordId};

/// An input error from planning SQL tests, as the test-phase error diagnostic it reports; `None` for any other error.
pub fn planning_error_diagnostic<'py>(
    py: Python<'py>,
    error: &PyErr,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let value: Bound<'py, PyAny> = error.value(py).clone().into_any();
    if !(value.is_instance(&error_class(py, ErrorId::CompileInput)?)?
        || value.is_instance(&error_class(py, ErrorId::PlannerInput)?)?)
    {
        return Ok(None);
    }
    let attribute = |name: &str| -> PyResult<Bound<'py, PyAny>> {
        Ok(value
            .getattr_opt(name)?
            .unwrap_or_else(|| py.None().into_bound(py)))
    };
    let location: Bound<'py, PyAny> =
        if value.is_instance(&error_class(py, ErrorId::SqlTestReference)?)? {
            attribute("location")?
        } else {
            py.None().into_bound(py)
        };
    new_record_with(
        py,
        RecordId::CompilerDiagnostic,
        &[
            ("phase", enum_member(py, RecordId::DiagnosticPhase, "TEST")?),
            (
                "severity",
                enum_member(py, RecordId::DiagnosticSeverity, "ERROR")?,
            ),
            ("code", attribute("code")?),
            ("message", value.str()?.into_any()),
            ("help", attribute("help")?),
            ("location", location),
        ],
    )
    .map(Some)
}
