//! The caps a run applied within their `warn_after`, as notes rather than warnings.

use crate::planner_resolution::_helpers::cursor::cursor_warnings::{
    cap_warns, future_evidence_message, start_evidence_message,
};
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyAnyMethods;

/// The note of each applied cap that stayed within its `warn_after`: the future end's, then the automatic start's.
pub fn cursor_cap_notes(
    future_safety: Option<&Bound<'_, PyAny>>,
    maximum_start_safety: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<String>> {
    let mut notes: Vec<String> = Vec::new();
    if let Some(evidence) = future_safety.filter(|evidence| !evidence.is_none()) {
        if !cap_warns(evidence)? {
            notes.push(future_evidence_message(evidence)?);
        }
    }
    if let Some(evidence) = maximum_start_safety.filter(|evidence| !evidence.is_none()) {
        if !cap_warns(evidence)? {
            notes.push(start_evidence_message(evidence)?);
        }
    }
    Ok(notes)
}
