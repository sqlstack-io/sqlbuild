//! The SQL models SQLMetric generates for semantic views that declare an export.

use crate::discovery::_helpers::sources::semantic_exports::{
    declaration_error, export_models, exported_views, loaded_semantics, reference_relations,
};
use crate::discovery::_helpers::sources::semantic_files::{semantic_declarations, semantic_text};
use crate::discovery::models::NativeModelFile;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_discovery::model_files::models::ModelFileOptions;
use sqlbuild_discovery::semantic_files::models::{Declared, SemanticFiles, ViewEntry};

/// One SQL model for each semantic view of the project at `project_dir` that declares an export, named after the view, reading the models and seeds of `model_files` and `seed_files` through `__ref` and `__seed`, tagged `sqlmetric_export` and found at `<semantic file>/<view>.sql`; none when no view declares one. Fails when the project's adapter is not DuckDB, a model header's semantics can't be read yet, SQLMetric refuses the project or the export, or the view's name or schema can't name a model; in a delta compile, asks for a full one.
pub fn semantic_export_models<'py>(
    project_dir: &Bound<'py, PyAny>,
    (extra_paths, adapter): (&[String], &str),
    (model_files, seed_files): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    options: &ModelFileOptions,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py: Python<'py> = project_dir.py();
    let declared: SemanticFiles = semantic_declarations(project_dir, extra_paths)?;
    let exported: Vec<&Declared<ViewEntry>> = exported_views(py, &declared, adapter)?;
    if exported.is_empty() {
        return Ok(Vec::new());
    }
    let models: Vec<Py<NativeModelFile>> = model_files.extract()?;
    let relations = reference_relations(&models, seed_files)?;
    let Some(text) = semantic_text(project_dir, extra_paths, &models, &relations)? else {
        return Err(declaration_error(
            py,
            "semantic views declare exports, but a model's semantic block can't be read before compile, so they can't be planned".to_owned(),
        ));
    };
    let loaded = loaded_semantics(py, &text)?;
    export_models(py, (&loaded, &models), &exported, (project_dir, options))
}
