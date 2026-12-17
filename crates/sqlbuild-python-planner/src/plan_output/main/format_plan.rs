//! The text plan grouped by reason with inline detail, optionally closed by its completion line.

use crate::plan_output::_helpers::plan_text::report;
use crate::plan_output::models::PlanTextFlags;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_core::cli_text::main::format_plan_completion::format_plan_completion;
use sqlbuild_core::cli_text::main::format_plan_text::format_plan_text;
use sqlbuild_core::cli_text::models::PlanTextReport;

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
