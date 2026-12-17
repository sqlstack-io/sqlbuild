//! Attach schema metadata to discovered model files.

use crate::compile_attachment::_helpers::model_inputs;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyTuple;

/// Attach schema metadata to discovered model files.
#[inline]
pub fn build_model_inputs<'py>(
    (discovered_inputs, context, native_project): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    (no_sql_validation, defer_model_sql_validation): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (external_sql_reference_resolver, compile_cache_dir): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyTuple>> {
    model_inputs::build_model_inputs(
        (discovered_inputs, context, native_project),
        (no_sql_validation, defer_model_sql_validation),
        (external_sql_reference_resolver, compile_cache_dir),
    )
}
