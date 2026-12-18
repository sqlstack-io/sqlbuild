//! Once a full compile has its diagnostics, decide why it ran in full if that was held, and say so.

use pyo3::prelude::{PyResult, Python};

/// Once a full compile has its diagnostics, decide why it ran in full if that was held, and say so.
pub fn settle_full_compile(py: Python<'_>) -> PyResult<()> {
    crate::compile_command::_helpers::invocation::full_compile_notice::settle(py, true)
}
