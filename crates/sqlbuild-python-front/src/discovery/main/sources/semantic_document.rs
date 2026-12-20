//! The `target/semantic.json` text of a discovered project, when it declares semantics.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::discovery::_helpers::sources::semantic_files::{
    model_sources, project_text, semantic_declarations,
};
use crate::discovery::models::NativeModelFile;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult};
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_discovery::semantic_files::models::SemanticFiles;
use sqlbuild_discovery::semantic_layer::main::layer_models::layer_models;
use sqlbuild_discovery::semantic_layer::main::semantic_json::semantic_json;
use sqlbuild_discovery::semantic_layer::main::time_spine_setting::time_spine_setting;
use sqlbuild_discovery::semantic_layer::models::{
    ModelSource, SemanticDocumentInput, TimeSpineSetting,
};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Each semantic file that declares a metric or view, with its text, in path order.
fn file_texts(root: &Path, declared: &SemanticFiles) -> PyResult<Vec<(String, String)>> {
    let paths: BTreeSet<&str> = declared
        .metrics
        .iter()
        .map(|metric| metric.path.as_str())
        .chain(declared.views.iter().map(|view| view.path.as_str()))
        .collect();
    paths
        .into_iter()
        .map(|path| Ok((path.to_owned(), std::fs::read_to_string(root.join(path))?)))
        .collect()
}

/// The `target/semantic.json` text of `discovered`, unless it is `None`, each model's relation read from `relations`; `None` when the project declares no semantics.
pub fn semantic_document(
    discovered: &Bound<'_, PyAny>,
    relations: &HashMap<String, String>,
) -> PyResult<Option<String>> {
    if discovered.is_none() {
        return Ok(None);
    }
    let project_dir: Bound<'_, PyAny> = native_field(discovered, "project_dir")?;
    if project_dir.is_none() {
        return Ok(None);
    }
    let extra_paths: Vec<String> =
        native_field(&native_field(discovered, "project_config")?, "extra_paths")?.extract()?;
    let declared = semantic_declarations(&project_dir, &extra_paths)?;
    let model_files: Vec<Py<NativeModelFile>> =
        native_field(discovered, "model_files")?.extract()?;
    let sources: Vec<ModelSource> = model_sources(&model_files);
    let Ok(models) = layer_models(&sources) else {
        return Ok(None);
    };
    let root: PathBuf = project_dir.extract()?;
    let spine: Option<TimeSpineSetting> =
        time_spine_setting((PROJECT_CONFIG_FILENAME, &project_text(&root)?), &sources);
    let files: Vec<(String, String)> = file_texts(&root, &declared)?;
    if models.is_empty() && files.is_empty() && spine.is_none() {
        return Ok(None);
    }
    Ok(Some(semantic_json(SemanticDocumentInput {
        models: &models,
        relations,
        files: &files,
        spine: spine.as_ref(),
    })))
}
