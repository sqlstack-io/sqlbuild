//! Report a progress update, a message or a phase, through `on_progress` when a callback is set.

use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

/// Report `update`, a message or a `PhaseProgress`, through `on_progress` when a callback is set.
pub fn progress<'py>(
    on_progress: &Bound<'py, PyAny>,
    update: impl IntoPyObject<'py>,
) -> PyResult<()> {
    if !on_progress.is_none() {
        on_progress.call1((update,))?;
    }
    Ok(())
}
