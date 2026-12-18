//! Validate and resolve the deferred target config.

use crate::compile_driver::_helpers::stages::deferral::deferred_target_config;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// Validate and resolve the deferred target config.
pub fn resolve_deferred_target_config<'py>(
    discovered_inputs: &Bound<'py, PyAny>,
    defer_to: &Bound<'py, PyAny>,
    current_target_name: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    deferred_target_config(discovered_inputs, defer_to, current_target_name)
}
