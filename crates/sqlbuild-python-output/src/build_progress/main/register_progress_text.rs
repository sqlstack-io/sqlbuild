//! Register the progress text functions and classes.

use crate::build_progress::_helpers::progress_text::HEADER_OPTIONS;
use crate::build_progress::_helpers::progress_text::VerboseInspectionWriter;
use crate::build_progress::_helpers::progress_text::format_expectation_detail;
use crate::build_progress::_helpers::progress_text::format_expectation_name;
use crate::build_progress::main::format_execution_header::format_execution_header;
use crate::build_progress::main::write_execution_header::write_execution_header;
use pyo3::prelude::{Bound, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_python_base::boundary::models::KeywordArguments;

/// Register the progress text functions and classes.
pub fn register_progress_text(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<VerboseInspectionWriter>()?;
    module.add_function(wrap_pyfunction!(format_execution_header, module)?)?;
    module.add_function(wrap_pyfunction!(write_execution_header_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(format_expectation_name, module)?)?;
    module.add_function(wrap_pyfunction!(format_expectation_detail, module)?)
}

/// Python entry for `write_execution_header`.
#[pyfunction]
#[pyo3(name = "write_execution_header", signature = (**options))]
pub fn write_execution_header_keywords(
    py: Python<'_>,
    options: Option<Bound<'_, PyDict>>,
) -> PyResult<()> {
    let arguments: KeywordArguments<'_> =
        KeywordArguments::read(py, "write_execution_header", options, HEADER_OPTIONS)?;
    let command: String = arguments.value("command")?.extract()?;
    let target: Option<String> = arguments.value("target")?.extract()?;
    let concurrency: i64 = arguments.value("concurrency")?.extract()?;
    let style: CliStyle = CliStyle {
        use_color: arguments.value("use_color")?.extract()?,
    };
    let engines: Option<String> = match arguments.passed("engines")? {
        true => arguments.value("engines")?.extract()?,
        false => None,
    };
    write_execution_header(
        &arguments.value("stream")?,
        style,
        (&command, target.as_deref(), concurrency),
        engines.as_deref(),
    )
}
