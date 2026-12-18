//! Rule out the running delta compile: returns the error that unwinds to its fallback.

use crate::compile_context::_helpers::delta;
use sqlbuild_core::full_compile::models::FullCompile;

/// Rule out the running delta compile: returns the error that unwinds to its fallback.
#[inline]
pub fn delta_unsupported(reason: impl Into<FullCompile>) -> pyo3::PyErr {
    delta::delta_unsupported(reason)
}
