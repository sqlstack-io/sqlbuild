//! The Python entry for `format_plan`.

use crate::plan_output::_helpers::plan_text::PLAN_OPTIONS;
use crate::plan_output::main::format_plan::format_plan;
use crate::plan_output::models::PlanTextFlags;
use pyo3::prelude::{Bound, PyAnyMethods, PyResult};
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

/// Python entry for `format_plan`; options not passed take their defaults.
#[python_entry("format_plan", keywords = PLAN_OPTIONS)]
fn format_plan_entry(arguments: KeywordArguments<'_>) -> PyResult<String> {
    let flag_or = |name: &str, default: bool| -> PyResult<bool> {
        if arguments.passed(name)? {
            arguments.flag(name)
        } else {
            Ok(default)
        }
    };
    let passed = |name: &str| -> PyResult<Option<Bound<'_, pyo3::PyAny>>> {
        if arguments.passed(name)? {
            arguments.value(name).map(Some)
        } else {
            Ok(None)
        }
    };
    format_plan(
        arguments.value("plan")?,
        (
            Some(arguments.value("display_options")?),
            passed("python_plan_entries")?,
        ),
        &PlanTextFlags {
            full_refresh: arguments.flag("full_refresh")?,
            use_color: flag_or("use_color", true)?,
            include_header: flag_or("include_header", true)?,
            include_direct_freshness_diagnostics: flag_or(
                "include_direct_freshness_diagnostics",
                true,
            )?,
            include_completion: arguments.flag("include_completion")?,
            changed_sections: passed("changed_sections")?
                .map(|sections| sections.extract())
                .transpose()?,
        },
    )
}
