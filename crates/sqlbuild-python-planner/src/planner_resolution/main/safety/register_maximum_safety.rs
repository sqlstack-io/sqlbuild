//! Register the maximum safety functions and classes.

use crate::planner_resolution::main::safety::maximum_allowed_start::maximum_allowed_start;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const MAXIMUM_ALLOWED_START_OPTIONS: (&[&str], &[&str]) = (
    &[
        "discovered_value",
        "cursor_grain",
        "invocation_time",
        "max_ahead",
    ],
    &[],
);

/// `maximum_allowed_start` for Python callers.
#[python_entry("maximum_allowed_start", keywords = MAXIMUM_ALLOWED_START_OPTIONS)]
fn maximum_allowed_start_keywords<'py>(args: KeywordArguments<'py>) -> pyo3::PyResult<String> {
    maximum_allowed_start(
        &args.value("discovered_value")?,
        &args.value("cursor_grain")?,
        &args.value("invocation_time")?,
        &args.value("max_ahead")?,
    )
}
