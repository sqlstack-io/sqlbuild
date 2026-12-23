//! Register native command-output capture.

use pyo3::prelude::{Bound, PyModule, PyResult};

use sqlbuild_python_output::output_capture::main::register_context::register_context;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    register_context(module)
}
