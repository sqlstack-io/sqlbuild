//! `warnings` followed by the future-end and automatic-start caps `bounds` carries, each a warning or, within its `warn_after`, a note.

use crate::planner_resolution::_helpers::cursor::cursor_warnings::{
    applied, cap_warns, future_evidence_message, start_evidence_message,
};
use crate::planner_resolution::_helpers::references::values::string;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyTuple;
use sqlbuild_core::constants::{AUTOMATIC_START_CAPPED_CODE, FUTURE_CURSOR_CAPPED_CODE};
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::types::RecordId;

/// `warnings` followed by the future-end and automatic-start caps `bounds` carries, each a warning or, within its `warn_after`, a note.
pub fn with_cursor_safety_warnings<'py>(
    warnings: &Bound<'py, PyAny>,
    model_name: &Bound<'py, PyAny>,
    bounds: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = warnings.py();
    let mut all: Vec<Bound<'py, PyAny>> = warnings
        .try_iter()?
        .collect::<PyResult<Vec<Bound<'py, PyAny>>>>()?;
    let caps = [
        (applied(bounds, "future_safety")?, FUTURE_CURSOR_CAPPED_CODE),
        (
            applied(bounds, "maximum_start_safety")?,
            AUTOMATIC_START_CAPPED_CODE,
        ),
    ];
    for (evidence, code) in caps {
        let Some(evidence) = evidence else { continue };
        let message = if code == FUTURE_CURSOR_CAPPED_CODE {
            future_evidence_message(&evidence)?
        } else {
            start_evidence_message(&evidence)?
        };
        let severity = if cap_warns(&evidence)? {
            "WARNING"
        } else {
            "INFO"
        };
        all.push(new_record_with(
            py,
            RecordId::PlanWarning,
            &[
                ("model_name", model_name.clone()),
                (
                    "severity",
                    enum_member(py, RecordId::WarningSeverity, severity)?,
                ),
                ("code", string(py, code)),
                ("message", string(py, &message)),
            ],
        )?);
    }
    Ok(PyTuple::new(py, all)?.into_any())
}
