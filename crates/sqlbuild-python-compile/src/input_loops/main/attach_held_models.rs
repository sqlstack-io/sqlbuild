//! Attach the models whose render waited for inferred columns, with the kept loop.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};

use crate::input_loops::_helpers::model::model_loop::{LoopClasses, LoopContext};
use crate::input_loops::_helpers::resources::function_loop::checked_table_function_arities;
use crate::input_loops::models::NativeModelLoop;
use sqlbuild_project::models::ReferenceRow;
use sqlbuild_python_front::model_config::models::ContractClasses;
use sqlbuild_python_project::compiled_project::models::NativeCompiledProject;
use sqlbuild_python_project::compiled_views::models::NativeModelInput;
use sqlbuild_python_project::resource_views::types::AttachedFunction;

/// Render and check the models the kept loop held, in the order it held them; return their views.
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
    let first: usize = project.borrow().inputs().len();
    let views: Vec<Bound<'py, NativeModelInput>> = NativeModelLoop::run(
        &model_loop,
        project.clone(),
        host.bind(py).clone(),
        (files, cache_dir),
    )?;
    let owner = project.borrow();
    let models: Vec<(String, Vec<ReferenceRow>)> = owner.inputs()[first..]
        .iter()
        .map(|record| {
            Ok((
                record.host.model_file.get().relative_text(py)?,
                record.references.clone(),
            ))
        })
        .collect::<PyResult<_>>()?;
    let functions: Vec<&AttachedFunction> = owner
        .functions()
        .iter()
        .map(|record| &record.attached)
        .collect();
    let model_loop: &NativeModelLoop = model_loop.get();
    let context: LoopContext<'_, 'py> = LoopContext {
        host: host.bind(py),
        classes: &model_loop
            .loop_classes
            .bind(py)
            .extract::<LoopClasses<'py>>()?,
        contracts: &model_loop
            .contract_classes
            .bind(py)
            .extract::<ContractClasses<'py>>()?,
        syntax: &model_loop.syntax,
    };
    checked_table_function_arities(&context, &models, &functions)?;
    Ok(views)
}
