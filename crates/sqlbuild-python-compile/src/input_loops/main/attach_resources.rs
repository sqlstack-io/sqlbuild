//! Pair every seed, then attach every function and source, in that order.

use crate::input_loops::_helpers::resources::attachment;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyTuple;

/// Pair every seed, then attach every function and source, in that order.
#[inline]
pub fn attach_resources<'py>(
    (discovered_inputs, native_project, settings): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    run: &Bound<'py, PyAny>,
    (no_sql_validation, python_functions_inherit_default_namespace): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
) -> PyResult<Bound<'py, PyTuple>> {
    attachment::attach_resources(
        (discovered_inputs, native_project, settings),
        run,
        (
            no_sql_validation,
            python_functions_inherit_default_namespace,
        ),
    )
}
