//! The selectors that select a frozen run's nodes back.

use pyo3::prelude::PyResult;
use sqlbuild_orchestration::runs::models::RunRequest;

use crate::job_settings::_helpers::frozen_selector::frozen_key_selectors;

/// One selector per frozen node; the build decides which of them run.
pub fn frozen_selectors(frozen: &RunRequest) -> PyResult<Vec<String>> {
    frozen_key_selectors(&frozen.selection)
}
