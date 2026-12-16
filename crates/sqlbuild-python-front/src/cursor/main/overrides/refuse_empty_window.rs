//! Refuse a cursor override window whose end leaves nothing to build.

use crate::cursor::main::scalars::render_value::render_value;
use crate::cursor::main::scalars::try_parse::try_parse;
use crate::cursor::models::CursorSession;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult};
use pyo3::types::PyString;
use sqlbuild_cursor::algebra::main::compare::compare;
use sqlbuild_cursor::algebra::models::{Scalar, ScalarValue};
use sqlbuild_cursor::planner::main::exclusive_end_override::exclusive_end_override;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::types::ErrorId;
use std::cmp::Ordering;

/// Untyped override text parsed as integers when both are whole numbers, else as timestamps or dates; `None` when either does not parse.
fn parsed_untyped<'py>(
    start: &Bound<'py, PyAny>,
    end: &Bound<'py, PyAny>,
) -> PyResult<Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> {
    let whole = |value: &Bound<'py, PyAny>| -> PyResult<bool> {
        let text: String = value.str()?.extract()?;
        let digits: &str = text.trim().trim_start_matches(['+', '-']);
        Ok(!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
    };
    let kind = PyString::new(
        start.py(),
        if whole(start)? && whole(end)? {
            "integer"
        } else {
            "timestamp"
        },
    )
    .into_any();
    Ok(try_parse(start, &kind)?.zip(try_parse(end, &kind)?))
}

/// Fail with `P001` unless the bound `end` names comes after `start`: a date end covers its own day and an integer end its own value, so only a time end may not equal the start.
pub fn refuse_empty_window(start: &Bound<'_, PyAny>, end: &Bound<'_, PyAny>) -> PyResult<()> {
    if start.is_none() || end.is_none() {
        return Ok(());
    }
    if start.is_instance_of::<PyString>() || end.is_instance_of::<PyString>() {
        return match parsed_untyped(start, end)? {
            Some((start, end)) => refuse_empty_window(&start, &end),
            None => Ok(()),
        };
    }
    let py = start.py();
    let session = CursorSession::new(py)?;
    let (first, last): (Scalar, Scalar) = (session.scalar(start)?, session.scalar(end)?);
    let bound: Scalar = session.checked(exclusive_end_override(&last))?;
    if session.checked(compare(&bound, &first, &session))? == Ordering::Greater {
        return Ok(());
    }
    let (start_text, end_text) = (render_value(start)?, render_value(end)?);
    let equal_time: bool = matches!(last.value, ScalarValue::Timestamp(_))
        && session.checked(compare(&last, &first, &session))? == Ordering::Equal;
    let (message, help) = if equal_time {
        let day: &str = start_text.get(..10).unwrap_or(&start_text);
        (
            format!("the end cursor {end_text} equals the start, so nothing would build"),
            format!("for the whole day, use `--end-cursor {day}` (or `--end-cursor-ts {day}`)"),
        )
    } else {
        (
            format!(
                "the end cursor {end_text} comes before the start cursor {start_text}, so nothing would build"
            ),
            "pass an end cursor at or after the start cursor".to_owned(),
        )
    };
    let text = |value: &str| PyString::new(py, value).into_any();
    let error = call_with(
        &error_class(py, ErrorId::PlannerInput)?,
        &[
            ("message", text(&message)),
            ("code", text("P001")),
            ("help", text(&help)),
        ],
    )?;
    Err(PyErr::from_value(error))
}
