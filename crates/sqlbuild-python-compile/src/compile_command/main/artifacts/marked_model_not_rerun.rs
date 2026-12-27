//! Whether the newest compile, which found errors, marked a model a passing delta compile does not rerun.

use crate::compile_command::_helpers::artifacts::failed_output;
use pyo3::prelude::PyResult;
use std::collections::HashSet;
use std::path::Path;

/// Whether the newest compile, which found errors, marked a model a passing delta compile does not rerun.
#[inline]
pub fn marked_model_not_rerun(
    target: &Path,
    rerun: &HashSet<String>,
    model_paths: &[String],
) -> PyResult<bool> {
    failed_output::marked_model_not_rerun(target, rerun, model_paths)
}
