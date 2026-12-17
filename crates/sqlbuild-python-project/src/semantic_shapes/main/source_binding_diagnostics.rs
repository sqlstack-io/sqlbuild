//! `source_binding_diagnostics(*, project, columns, profile, selected_keys)`.

use crate::semantic_shapes::_helpers::source_bindings;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyTuple;

/// `source_binding_diagnostics(*, project, columns, profile, selected_keys)`.
#[inline]
pub fn source_binding_diagnostics<'py>(
    project: &Bound<'py, PyAny>,
    columns: &Bound<'py, PyAny>,
    profile: &Bound<'py, PyAny>,
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    source_bindings::source_binding_diagnostics(project, columns, profile, selected_keys)
}
