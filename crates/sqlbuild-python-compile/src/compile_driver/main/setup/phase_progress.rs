//! Report a phase's start or end through `on_progress` when a callback is set.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::build_progress::models::PhaseProgress;

/// Report `progress` through `on_progress` when a callback is set.
pub fn phase_progress(on_progress: &Bound<'_, PyAny>, progress: PhaseProgress) -> PyResult<()> {
    if !on_progress.is_none() {
        on_progress.call1((progress,))?;
    }
    Ok(())
}
