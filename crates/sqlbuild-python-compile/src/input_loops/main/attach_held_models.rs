//! Attach the models whose render waited for inferred columns, with the kept loop.

use pyo3::prelude::{Bound, PyAny, PyResult, Python};

use crate::input_loops::models::NativeModelLoop;
use sqlbuild_python_project::compiled_project::models::NativeCompiledProject;
use sqlbuild_python_project::compiled_views::models::NativeModelInput;

/// Render the models the kept loop held, in the order it held them; return each model's view.
pub fn attach_held_models<'py>(
    project: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, NativeModelInput>>> {
    let py: Python<'py> = project.py();
    let project: &Bound<'py, NativeCompiledProject> = project.cast()?;
    let (model_loop, host) = project.borrow().attachment_loop(py)?;
    let model_loop: Bound<'py, NativeModelLoop> = model_loop.bind(py).cast()?.clone();
    let (files, cache_dir) = model_loop.get().take_held();
    if files.is_empty() {
        return Ok(Vec::new());
    }
    NativeModelLoop::run(
        &model_loop,
        project.clone(),
        host.bind(py).clone(),
        (files, cache_dir),
    )
}
