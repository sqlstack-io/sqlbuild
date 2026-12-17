//! Register the plan text functions and classes.

use crate::plan_output::_helpers::plan_text::PLAN_OPTIONS;
use crate::plan_output::main::format_plan::format_plan;
use crate::plan_output::models::PlanTextFlags;
use pyo3::prelude::{Bound, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;

/// Register the plan text functions and classes.
pub fn register_plan_text(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(format_plan_keywords, module)?)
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
