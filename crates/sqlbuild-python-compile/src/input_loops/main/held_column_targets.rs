//! The models the held renders wait for.

use pyo3::prelude::{Bound, PyAny, PyResult, Python};

use crate::input_loops::models::NativeModelLoop;
use sqlbuild_python_project::compiled_project::models::NativeCompiledProject;

/// Each model the kept loop held, with the model whose inferred columns it waits for, in held order.
pub fn held_column_targets(project: &Bound<'_, PyAny>) -> PyResult<Vec<(String, String)>> {
    let py: Python<'_> = project.py();
    let project: &Bound<'_, NativeCompiledProject> = project.cast()?;
    let (model_loop, _) = project.borrow().attachment_loop(py)?;
    let model_loop: &Bound<'_, NativeModelLoop> = model_loop.bind(py).cast()?;
    Ok(model_loop.get().held_targets())
}
