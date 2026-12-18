//! Register the guidance functions and classes.

use crate::discovery::_helpers::failures::guidance::setting_text;
use crate::discovery::_helpers::failures::guidance::snippet_help;
use crate::discovery::_helpers::failures::guidance::sql_analysis_off_guidance;
use crate::discovery::main::failures::explicit_references_help::explicit_references_help;
use crate::discovery::main::failures::microbatch_guidance::microbatch_guidance;
use pyo3::prelude::{Bound, PyAnyMethods, PyModule, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_config::project::main::setting_help_text::setting_help_text;
use sqlbuild_config::project::models::SettingSite;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the guidance functions and classes.
pub fn register_guidance(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(setting_help, module)?,
            wrap_pyfunction!(snippet_help, module)?,
            wrap_pyfunction!(sql_analysis_off_guidance, module)?,
            wrap_pyfunction!(microbatch_guidance, module)?,
            wrap_pyfunction!(explicit_references_help, module)?,
        ],
    )?;
    Ok(())
}

/// Render `<purpose>, set this in <file>:` followed by the exact TOML section and key.
#[pyfunction]
#[pyo3(signature = (**options))]
fn setting_help<'py>(py: Python<'py>, options: Option<Bound<'py, PyDict>>) -> PyResult<String> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "setting_help",
        options,
        (&["purpose", "file_name", "section", "key", "value"], &[]),
    )?;
    let text = |name: &str| -> PyResult<String> { arguments.value(name)?.extract() };
    let (file_name, section, key): (String, String, String) =
        (text("file_name")?, text("section")?, text("key")?);
    Ok(setting_help_text(
        &text("purpose")?,
        SettingSite {
            file_name: &file_name,
            section: &section,
            key: &key,
        },
        &setting_text(&arguments.value("value")?)?,
    ))
}
