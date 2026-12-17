//! Maximum allowed start.

use crate::planner_resolution::_helpers::cursor::cursor_bounds::required_scalar;
use crate::planner_resolution::_helpers::cursor::cursor_safety::{horizon, safety_duration};
use crate::planner_resolution::_helpers::references::values::string;
use pyo3::prelude::PyAny;
use pyo3::prelude::{Bound, PyResult, Python};
use sqlbuild_cursor::algebra::main::render::render;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_front::cursor::models::CursorSession;

const MAXIMUM_ALLOWED_START_OPTIONS: (&[&str], &[&str]) = (
    &[
        "discovered_value",
        "cursor_grain",
        "invocation_time",
        "max_ahead",
    ],
    &[],
);

#[python_entry("maximum_allowed_start", keywords = MAXIMUM_ALLOWED_START_OPTIONS)]
pub fn maximum_allowed_start<'py>(
    discovered_value: &Bound<'py, PyAny>,
    cursor_grain: &Bound<'py, PyAny>,
    invocation_time: &Bound<'py, PyAny>,
    max_ahead: &Bound<'py, PyAny>,
) -> PyResult<String> {
    let py: Python<'py> = discovered_value.py();
    let session = CursorSession::new(py)?;
    let discovered = required_scalar(&session, discovered_value, &string(py, "timestamp"))?;
    let duration = safety_duration(max_ahead, false)?;
    session.checked(render(
        &horizon(
            &session,
            &session.python_scalar(&discovered)?,
            (invocation_time, cursor_grain),
            &duration,
        )?,
        &session,
    ))
}
