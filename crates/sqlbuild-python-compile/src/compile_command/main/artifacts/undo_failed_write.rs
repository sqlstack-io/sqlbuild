//! After a write that stopped on an error, put back what was set aside before it.

use crate::compile_command::_helpers::artifacts::failed_output;
use pyo3::prelude::PyResult;
use std::path::Path;

/// After a write that stopped on an error, put back what was set aside before it: the newest output moves to `target/compiled-failed/` and the last passing compile returns to `target/compiled/`.
#[inline]
pub fn undo_failed_write(target: &Path) -> PyResult<()> {
    failed_output::undo_failed_write(target)
}
