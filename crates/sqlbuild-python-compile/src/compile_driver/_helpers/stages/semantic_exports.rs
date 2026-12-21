//! Models SQLMetric generates for semantic views that declare an export, built like the project's own.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyTuple};
use sqlbuild_discovery::model_files::main::model_file_options::model_file_options;
use sqlbuild_discovery::model_files::models::ModelFileOptions;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::discovery::main::sources::semantic_export_models::semantic_export_models;

/// Add each semantic view's export to the discovered model files, as a model built on `adapter`; `flags` are the model files' `(implicit alias columns, output locations)`.
pub(crate) fn with_semantic_exports(
    declarations: &Bound<'_, PyDict>,
    (project_dir, project_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    (adapter, flags): (&str, (bool, bool)),
) -> PyResult<()> {
    let (Some(model_files), Some(seed_files)) = (
        declarations.get_item("model_files")?,
        declarations.get_item("seed_files")?,
    ) else {
        return Ok(());
    };
    let extra_paths: Vec<String> = native_field(project_config, "extra_paths")?.extract()?;
    let options: ModelFileOptions = model_file_options(
        flags,
        injection().map(|injection| std::sync::Arc::new(injection.model_paths.clone())),
    );
    let generated = semantic_export_models(
        project_dir,
        (&extra_paths, adapter),
        (&model_files, &seed_files),
        &options,
    )?;
    if generated.is_empty() {
        return Ok(());
    }
    let mut all: Vec<Bound<'_, PyAny>> = model_files.try_iter()?.collect::<PyResult<_>>()?;
    all.extend(generated);
    declarations.set_item("model_files", PyTuple::new(declarations.py(), all)?)
}
