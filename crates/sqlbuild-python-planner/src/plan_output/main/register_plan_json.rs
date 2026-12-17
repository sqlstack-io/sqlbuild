//! Register the plan json functions and classes.

use crate::plan_output::constants::CHANGED_KEY;
use crate::plan_output::main::format_plan_json::format_plan_json;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_core::plan_display::constants::SYNCED_COPY_KEY;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const FORMAT_PLAN_JSON_OPTIONS: (&[&str], &[&str]) = (
    &["plan"],
    &["python_plan_entries", SYNCED_COPY_KEY, CHANGED_KEY],
);

/// Python entry for `format_plan_json`; options not passed take their defaults.
#[python_entry("format_plan_json", keywords = FORMAT_PLAN_JSON_OPTIONS)]
fn format_plan_json_keywords(arguments: KeywordArguments<'_>) -> PyResult<String> {
    let passed = |name: &str| -> PyResult<Option<Bound<'_, PyAny>>> {
        if arguments.passed(name)? {
            arguments.value(name).map(Some)
        } else {
            Ok(None)
        }
    };
    format_plan_json(
        arguments.value("plan")?,
        passed("python_plan_entries")?,
        passed(SYNCED_COPY_KEY)?,
        passed(CHANGED_KEY)?,
    )
}
