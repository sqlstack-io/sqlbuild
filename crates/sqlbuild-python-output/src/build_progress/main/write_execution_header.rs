//! Write an execution header for command progress output.

use crate::build_progress::_helpers::progress_text::HEADER_OPTIONS;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_core::progress::main::execution_header_text::execution_header_text;
use sqlbuild_python_base::boundary::models::KeywordArguments;

/// Write an execution header for command progress output.
pub fn write_execution_header(
    stream: &Bound<'_, PyAny>,
    style: CliStyle,
    (command, target, concurrency): (&str, Option<&str>, i64),
    engines: Option<&str>,
) -> PyResult<()> {
    let text: String = execution_header_text(style, (command, target, concurrency), engines);
    stream.call_method1("write", (text,))?;
    stream.call_method0("flush")?;
    Ok(())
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
