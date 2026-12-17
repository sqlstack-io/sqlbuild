//! The text plan grouped by reason with inline detail, optionally closed by its completion line.

use crate::plan_output::_helpers::plan_text::PLAN_OPTIONS;
use crate::plan_output::_helpers::plan_text::report;
use crate::plan_output::models::PlanTextFlags;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_core::cli_text::main::format_plan_completion::format_plan_completion;
use sqlbuild_core::cli_text::main::format_plan_text::format_plan_text;
use sqlbuild_core::cli_text::models::PlanTextReport;
use sqlbuild_python_base::boundary::models::KeywordArguments;

/// The text plan grouped by reason with inline detail, optionally closed by its completion line.
pub fn format_plan(
    plan: Bound<'_, PyAny>,
    (display_options, python_plan_entries): (Option<Bound<'_, PyAny>>, Option<Bound<'_, PyAny>>),
    options: &PlanTextFlags,
) -> PyResult<String> {
    let report: PlanTextReport = report(&plan, (display_options, python_plan_entries), options)?;
    let mut text: String = format_plan_text(&report);
    if let Some(sections) = &options.changed_sections {
        text = format!("{text}\n\n{sections}");
    }
    if !options.include_completion {
        return Ok(text);
    }
    Ok(format!("{text}\n\n{}", format_plan_completion(&report)))
}

/// Python entry for `format_plan`; options not passed take their defaults.
#[pyfunction]
#[pyo3(name = "format_plan", signature = (**options))]
pub fn format_plan_keywords(
    py: Python<'_>,
    options: Option<Bound<'_, PyDict>>,
) -> PyResult<String> {
    let arguments: KeywordArguments<'_> =
        KeywordArguments::read(py, "format_plan", options, PLAN_OPTIONS)?;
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
