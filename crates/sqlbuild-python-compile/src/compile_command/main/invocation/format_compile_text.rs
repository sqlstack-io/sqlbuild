//! The human-readable compile report.

use crate::compile_command::_helpers::invocation::report;
use crate::compile_command::models::{CompileReportArguments, CompileTextOptions};
use pyo3::prelude::{Bound, PyResult};
use pyo3::types::PyString;

/// The human-readable compile report.
#[inline]
pub fn format_compile_text<'py>(
    arguments: &CompileReportArguments<'py>,
    options: &CompileTextOptions,
) -> PyResult<Bound<'py, PyString>> {
    report::format_compile_text(arguments, options)
}
