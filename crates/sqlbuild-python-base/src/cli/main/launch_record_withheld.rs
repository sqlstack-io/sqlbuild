//! Whether this invocation needs work the native launcher cannot replay.

use crate::cli::_helpers::launch_state;
use pyo3::prelude::{PyResult, Python};

/// Whether this invocation needs work the native launcher cannot replay.
#[inline]
pub fn launch_record_withheld(py: Python<'_>) -> PyResult<bool> {
    launch_state::launch_record_withheld(py)
}
