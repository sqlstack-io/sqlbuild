//! Register the progress text functions and classes.

use crate::build_progress::_helpers::progress_text::HEADER_OPTIONS;
use crate::build_progress::_helpers::progress_text::VerboseInspectionWriter;
use crate::build_progress::_helpers::progress_text::format_expectation_detail;
use crate::build_progress::_helpers::progress_text::format_expectation_name;
use crate::build_progress::main::format_execution_header::format_execution_header;
use crate::build_progress::main::write_execution_header::write_execution_header;
use pyo3::prelude::{Bound, PyAnyMethods, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the progress text functions and classes.
pub fn register_progress_text(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<VerboseInspectionWriter>()?;
    add_functions(
        module,
        [
            wrap_pyfunction!(format_execution_header, module)?,
            wrap_pyfunction!(format_expectation_name, module)?,
            wrap_pyfunction!(format_expectation_detail, module)?,
        ],
    )?;
    Ok(())
}

/// Python entry for `write_execution_header`.
#[python_entry("write_execution_header", keywords = HEADER_OPTIONS)]
fn write_execution_header_keywords(arguments: KeywordArguments<'_>) -> PyResult<()> {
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
