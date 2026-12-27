//! The header that starts each failing model's file, by the model's project-relative path.

use crate::compile_command::_helpers::artifacts::failed_output;
use pyo3::prelude::{Bound, PyAny, PyResult};
use std::collections::HashMap;

/// The header that starts each failing model's file, by the model's project-relative path: a line saying it is not buildable, then one line per error.
#[inline]
pub fn failed_headers(
    diagnostics: &Bound<'_, PyAny>,
    project_dir: &Bound<'_, PyAny>,
) -> PyResult<HashMap<String, String>> {
    failed_output::failed_headers(diagnostics, project_dir)
}
