//! End a phase as failed through `on_progress` when its body raised.

use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::build_progress::models::PhaseProgress;

use crate::compile_driver::main::setup::progress::progress;

/// Pass a phase body's result through, reporting the phase as failed when it raised; an error reporting that line never replaces the body's.
pub fn failed_progress<'py, T>(
    on_progress: &Bound<'py, PyAny>,
    (name, seconds): (&str, f64),
    result: PyResult<T>,
) -> PyResult<T> {
    if result.is_err() {
        let _ = progress(
            on_progress,
            PhaseProgress::failed(name, seconds, String::new()),
        );
    }
    result
}
