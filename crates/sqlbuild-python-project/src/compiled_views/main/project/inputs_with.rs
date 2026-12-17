//! The compile inputs with `changes`; a native view shares its owner's model inputs.

use crate::compiled_views::_helpers::project::records::with_changes;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::records::types::RecordId;

/// The compile inputs with the field `changes`; a native view shares its owner's model inputs.
pub fn inputs_with<'py>(
    inputs: &Bound<'py, PyAny>,
    changes: &[(&str, Bound<'py, PyAny>)],
) -> PyResult<Bound<'py, PyAny>> {
    with_changes(
        inputs,
        RecordId::CompileProjectInputs,
        Some(keywords(inputs.py(), changes)?),
    )
}

/// The compile inputs with `changes`; a native view shares its owner's model inputs.
#[pyfunction]
#[pyo3(name = "inputs_with", signature = (*, inputs, **changes))]
pub(crate) fn inputs_with_keywords<'py>(
    inputs: &Bound<'py, PyAny>,
    changes: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    with_changes(inputs, RecordId::CompileProjectInputs, changes)
}
