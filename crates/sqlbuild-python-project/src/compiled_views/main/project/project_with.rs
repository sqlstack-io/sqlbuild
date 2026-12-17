//! The project with `changes`; a native view shares its owner's models.

use crate::compiled_views::_helpers::project::records::with_changes;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::records::types::RecordId;

/// The project with the field `changes`; a native view shares its owner's models.
pub fn project_with<'py>(
    project: &Bound<'py, PyAny>,
    changes: &[(&str, Bound<'py, PyAny>)],
) -> PyResult<Bound<'py, PyAny>> {
    with_changes(
        project,
        RecordId::CompiledProject,
        Some(keywords(project.py(), changes)?),
    )
}
