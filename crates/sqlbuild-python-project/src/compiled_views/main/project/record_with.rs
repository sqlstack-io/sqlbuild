//! A compiled-project record with some fields changed.

use crate::compiled_views::_helpers::project::records::with_changes;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::records::types::RecordId;

/// `value`, a `class` record or its native view, with the fields `changes`; a native view shares
/// its owner's models and model inputs.
pub fn record_with<'py>(
    value: &Bound<'py, PyAny>,
    class: RecordId,
    changes: &[(&str, Bound<'py, PyAny>)],
) -> PyResult<Bound<'py, PyAny>> {
    with_changes(value, class, Some(keywords(value.py(), changes)?))
}
