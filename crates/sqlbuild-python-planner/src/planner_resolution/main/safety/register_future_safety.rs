//! Register the future safety functions and classes.

use crate::planner_resolution::_helpers::safety::future_safety::resolve_future_cursor_safety;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const RESOLVE_FUTURE_CURSOR_SAFETY_OPTIONS: (&[&str], &[&str]) = (
    &[
        "bounds",
        "cursor_type",
        "cursor_grain",
        "config",
        "invocation_time",
        "has_complete_override",
    ],
    &["input_evidence"],
);

/// `resolve_future_cursor_safety` for Python callers.
#[python_entry("resolve_future_cursor_safety", keywords = RESOLVE_FUTURE_CURSOR_SAFETY_OPTIONS)]
fn resolve_future_cursor_safety_keywords<'py>(
    args: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    resolve_future_cursor_safety(
        &args.value("bounds")?,
        (&args.value("cursor_type")?, &args.value("cursor_grain")?),
        (&args.value("config")?, &args.value("invocation_time")?),
        (
            &args.value("has_complete_override")?,
            &args.value("input_evidence")?,
        ),
    )
}
