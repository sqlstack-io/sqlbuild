//! Prominent warnings, or notes within `warn_after`, for applied future-end and automatic-start cursor safety.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::pyfunction;
use pyo3::types::PyString;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::cursor::main::scalars::render_value::render_value;

fn rendered(evidence: &Bound<'_, PyAny>, field: &str) -> PyResult<String> {
    render_value(&native_field(evidence, field)?)
}

/// Whether an applied cap's evidence reports it as a warning; a cap within its `warn_after` is a note.
pub(crate) fn cap_warns(evidence: &Bound<'_, PyAny>) -> PyResult<bool> {
    native_field(evidence, "warns")?.is_truthy()
}

/// `message`, with why it is a note when the cap was within its `warn_after`.
fn with_reason(message: String, evidence: &Bound<'_, PyAny>) -> PyResult<String> {
    if cap_warns(evidence)? {
        return Ok(message);
    }
    Ok(format!(
        "{message} Within warn_after '{}', so not a warning.",
        native_field(evidence, "warn_after")?.str()?
    ))
}

/// The message of one applied future-end cap.
pub(crate) fn future_evidence_message(evidence: &Bound<'_, PyAny>) -> PyResult<String> {
    with_reason(
        format!(
            "FUTURE CURSOR CAPPED: discovered bounds ['{}', '{}'), applied bounds ['{}', '{}').",
            rendered(evidence, "discovered_start")?,
            rendered(evidence, "discovered_end")?,
            rendered(evidence, "applied_start")?,
            rendered(evidence, "applied_end")?,
        ),
        evidence,
    )
}

/// The message of one applied automatic-start cap, distinguishing start recovery from future-end capping.
pub(crate) fn start_evidence_message(evidence: &Bound<'_, PyAny>) -> PyResult<String> {
    let highest = native_field(evidence, "highest_eligible_target_max")?;
    let highest = if highest.is_none() {
        "None".to_owned()
    } else {
        PyString::new(evidence.py(), &render_value(&highest)?)
            .repr()?
            .extract()?
    };
    with_reason(
        format!(
            "AUTOMATIC START CAPPED: physical target MAX '{}' exceeded horizon '{}'; highest \
             eligible target MAX={highest}, effective post-lookback start='{}', action={}, \
             input={}.{}.",
            rendered(evidence, "physical_target_max")?,
            rendered(evidence, "maximum_allowed_start")?,
            rendered(evidence, "effective_start")?,
            native_field(&native_field(evidence, "action")?, "value")?.str()?,
            native_field(evidence, "target_relation")?.str()?,
            native_field(evidence, "cursor_column")?.str()?,
        ),
        evidence,
    )
}

/// The evidence `field` of `bounds`, or `None` when no cap applied.
pub(crate) fn applied<'py>(
    bounds: &Bound<'py, PyAny>,
    field: &str,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    if bounds.is_none() {
        return Ok(None);
    }
    let evidence = native_field(bounds, field)?;
    Ok((!evidence.is_none()).then_some(evidence))
}

/// The `message` of the cap evidence `field` of `bounds`; `None` when none applied or it was within `warn_after`.
fn cap_warning(
    bounds: &Bound<'_, PyAny>,
    field: &str,
    message: fn(&Bound<'_, PyAny>) -> PyResult<String>,
) -> PyResult<Option<String>> {
    match applied(bounds, field)? {
        Some(evidence) if cap_warns(&evidence)? => message(&evidence).map(Some),
        _ => Ok(None),
    }
}

/// The warning of an applied future cursor cap; `None` when none applied or it was within `warn_after`.
#[pyfunction]
#[pyo3(signature = (bounds, /))]
pub(crate) fn future_cursor_cap_warning(bounds: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    cap_warning(bounds, "future_safety", future_evidence_message)
}

/// The warning of an applied automatic-start cap; `None` when none applied or it was within `warn_after`.
#[pyfunction]
#[pyo3(signature = (bounds, /))]
pub(crate) fn maximum_start_cap_warning(bounds: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    cap_warning(bounds, "maximum_start_safety", start_evidence_message)
}
