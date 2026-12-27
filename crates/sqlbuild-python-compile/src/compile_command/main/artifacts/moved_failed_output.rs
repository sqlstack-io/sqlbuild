//! After a write that found errors, move the output to `target/compiled-failed/`, putting the last passing compile back at `target/compiled/`.

use crate::compile_command::_helpers::artifacts::failed_output;
use crate::compile_command::types::ArtifactRecorder;
use pyo3::prelude::{PyResult, Python};
use std::collections::HashMap;
use std::path::Path;

/// After a write that found errors, move the output to `target/compiled-failed/`, putting the last passing compile back at `target/compiled/`. A failing model without its header gets it, and the recorder follows each rewrite and the move. Returns the failing models' files, relative to `target/compiled-failed/` and sorted.
#[inline]
pub fn moved_failed_output(
    target: &Path,
    (model_paths, headers): (&[String], &HashMap<String, String>),
    recorder: ArtifactRecorder<'_>,
    py: Python<'_>,
) -> PyResult<Vec<String>> {
    failed_output::moved_failed_output(target, (model_paths, headers), recorder, py)
}
