//! After a write that stopped on an error, put back what was set aside before it.

use crate::compile_command::_helpers::artifacts::failed_output;
use pyo3::prelude::{PyResult, Python};
use std::path::Path;

/// After a write that stopped on an error, put back what was set aside before it: the newest output moves to `target/compiled-failed/` and the last passing compile returns to `target/compiled/` and its manifest files to the top of `target/`.
#[inline]
pub fn undo_failed_write(target: &Path, py: Python<'_>) -> PyResult<()> {
    failed_output::undo_failed_write(target, py)
}
