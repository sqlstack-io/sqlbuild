//! Every metric and semantic view of `project_dir`, and each reference they and model headers make, or `DeclarationParseError` (D013).

use crate::discovery::_helpers::failures::raised::{
    failure_error, relative_read_error, stage_error,
};
use crate::discovery::_helpers::project::project_config::configured;
use crate::discovery::models::NativeModelFile;
use dagnet_discovery::tree::models::ProjectTree;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_config::project::main::load_time_spine_config::load_time_spine_config;
use sqlbuild_config::project::models::TimeSpineConfig;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_discovery::semantic_files::main::semantic_files::semantic_files;
use sqlbuild_discovery::semantic_files::models::{SemanticFailure, SemanticFiles};
use sqlbuild_discovery::semantic_layer::main::check_semantic_layer::check_semantic_layer;
use sqlbuild_discovery::semantic_layer::main::layer_models::{layer_models, time_spine_setting};
use sqlbuild_discovery::semantic_layer::models::{LayerModel, ModelSource, TimeSpineSetting};
use std::path::PathBuf;

/// Every metric and semantic view below `semantic/`, unless `extra_paths` lists it, or the first problem with them.
pub(crate) fn semantic_declarations(
    project_dir: &Bound<'_, PyAny>,
    extra_paths: &[String],
) -> PyResult<SemanticFiles> {
    let root: PathBuf = project_dir.extract()?;
    let tree = ProjectTree::new(&root);
    project_dir
        .py()
        .detach(|| semantic_files(&tree, extra_paths))
        .map_err(|failure| match failure {
            SemanticFailure::Declaration(failure) => failure_error(project_dir.py(), failure),
            SemanticFailure::Unreadable {
                relative_path,
                failure,
            } => relative_read_error((&tree, project_dir), relative_path, failure),
            SemanticFailure::Stage(failure) => stage_error(&tree, project_dir, failure),
        })
}

/// Each model file Rust discovered, as the semantic layer reads it.
fn model_sources(model_files: &[pyo3::Py<NativeModelFile>]) -> Vec<ModelSource> {
    model_files
        .iter()
        .filter_map(|file| {
            let file: &NativeModelFile = file.get();
            let texts = file.paths.texts.as_ref()?;
            Some(ModelSource {
                name: texts.name.clone(),
                path: texts.posix_path.clone(),
                contents: file.contents.clone(),
                values: file.native_header_values()?.clone(),
            })
        })
        .collect()
}

/// Raise the first reference a model header or semantic file makes to something the project does not declare.
pub(crate) fn reject_unknown_semantic_references(
    project_dir: &Bound<'_, PyAny>,
    model_files: &[pyo3::Py<NativeModelFile>],
    files: &SemanticFiles,
) -> PyResult<()> {
    let sources: Vec<ModelSource> = model_sources(model_files);
    let Some(models) = layer_models(&sources) else {
        return Ok(());
    };
    let spine: Option<TimeSpineConfig> = configured(project_dir, load_time_spine_config)?;
    if models.is_empty() && files.metrics.is_empty() && files.views.is_empty() && spine.is_none() {
        return Ok(());
    }
    let root: PathBuf = project_dir.extract()?;
    let text: String =
        std::fs::read_to_string(root.join(PROJECT_CONFIG_FILENAME)).unwrap_or_default();
    let setting: Option<TimeSpineSetting> = spine.map(|spine| {
        time_spine_setting(
            (&spine.model, &spine.column),
            (PROJECT_CONFIG_FILENAME, &text),
            &sources,
        )
    });
    let names: Vec<String> = sources.iter().map(|source| source.name.clone()).collect();
    let models: &[LayerModel] = &models;
    check_semantic_layer(models, files, (setting.as_ref(), &names))
        .map_err(|failure| failure_error(project_dir.py(), failure))
}
