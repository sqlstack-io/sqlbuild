//! Before a write, put the output the writer should update at `target/compiled/`: the newest output for a delta compile or a compile that found errors, and the last passing compile for a passing full one, setting the last passing compile and its manifest files aside when this compile found errors.

use crate::compile_command::_helpers::artifacts::failed_output;
use pyo3::prelude::{PyResult, Python};
use std::path::Path;

/// Before a write, put the output the writer should update at `target/compiled/`: the newest output for a delta compile or a compile that found errors, and the last passing compile for a passing full one, setting the last passing compile and its manifest files aside when this compile found errors.
#[inline]
pub fn newest_output_at_compiled(
    target: &Path,
    analysis_failed: bool,
    delta: bool,
    py: Python<'_>,
) -> PyResult<()> {
    failed_output::newest_output_at_compiled(target, analysis_failed, delta, py)
}
