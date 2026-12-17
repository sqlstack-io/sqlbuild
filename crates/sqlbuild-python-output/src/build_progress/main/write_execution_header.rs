//! Write an execution header for command progress output.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_core::progress::main::execution_header_text::execution_header_text;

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
