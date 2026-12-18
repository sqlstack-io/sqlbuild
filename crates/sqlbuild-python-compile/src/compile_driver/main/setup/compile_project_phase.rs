//! Compile a project without opening a warehouse planning connection.

use crate::compile_driver::main::setup::compiled_phase::compiled_phase;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// Compile a project without opening a warehouse planning connection.
pub fn compile_project_phase<'py>(
    (discovered_inputs, adapter): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    options: &Bound<'py, PyAny>,
    on_progress: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    compiled_phase((discovered_inputs, adapter), options, on_progress, None)
}
