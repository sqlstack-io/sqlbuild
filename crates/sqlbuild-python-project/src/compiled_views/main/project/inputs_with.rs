//! The compile inputs with `changes`; a native view shares its owner's model inputs.

use crate::compiled_views::_helpers::project::records::with_changes;
use pyo3::prelude::{Bound, PyAny, PyResult};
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
