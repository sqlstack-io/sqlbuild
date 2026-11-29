//! The status a compile shows its phases on.

use pyo3::prelude::{Bound, PyAny, PyResult};

use crate::compile_driver::_helpers::stages::command;

/// A spinner on a terminal and phase lines elsewhere, or `None` with `--json`.
pub fn compile_status<'py>(request: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    command::compile_status(request)
}
