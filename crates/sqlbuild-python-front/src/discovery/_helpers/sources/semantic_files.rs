//! Every metric and semantic view of `project_dir`, and each reference they and model headers make, or `DeclarationParseError` (D013).

use crate::discovery::_helpers::failures::raised::{
    failure_error, relative_read_error, stage_error,
};
use crate::discovery::constants::{UNWRITTEN_NOTE_PREFIX, UNWRITTEN_NOTE_SUFFIX};
use crate::discovery::models::NativeModelFile;
use dagnet_discovery::tree::models::ProjectTree;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_core::missing_files::main::unless_missing::unless_missing;
use sqlbuild_discovery::project_validation::models::ProjectFacts;
use sqlbuild_discovery::semantic_files::main::semantic_files::semantic_files;
use sqlbuild_discovery::semantic_files::models::{SemanticFailure, SemanticFiles};
use sqlbuild_discovery::semantic_layer::main::check_semantic_layer::check_semantic_layer;
use sqlbuild_discovery::semantic_layer::main::layer_models::layer_models;
use sqlbuild_discovery::semantic_layer::main::semantic_json::semantic_json;
use sqlbuild_discovery::semantic_layer::main::time_spine_setting::time_spine_setting;
use sqlbuild_discovery::semantic_layer::models::SemanticDocumentInput;
use sqlbuild_discovery::semantic_layer::models::{LayerModel, ModelSource, TimeSpineSetting};
use sqlbuild_python_base::native_host::main::write_console::write_console;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

/// The note `sqb compile` prints when a schema-bound model stops the semantic reference checks.
const SCHEMA_BOUND_NOTE_PREFIX: &str = "note: semantic references aren't checked: model ";
const SCHEMA_BOUND_NOTE_SUFFIX: &str =
    " binds a model_schema whose columns its keys name, which compile checks later";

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

/// The text of `sqlbuild_project.toml` under `root`, empty when there is none.
pub(crate) fn project_text(root: &std::path::Path) -> PyResult<String> {
    Ok(unless_missing(std::fs::read_to_string(
        root.join(PROJECT_CONFIG_FILENAME),
    ))?)
}

/// The name of every model, seed, source and Python node, any of which can be the time spine.
fn resource_names(facts: &ProjectFacts) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    names.extend(facts.models.iter().map(|model| model.file.name.clone()));
    names.extend(facts.seeds.iter().map(|seed| seed.file.name.clone()));
    for file in &facts.sources {
        names.extend(file.entries.iter().map(|source| source.name.clone()));
    }
    names.extend(facts.nodes.iter().map(|node| node.name.clone()));
    names
}

/// Each model file Rust discovered, as the semantic layer reads it.
pub(crate) fn model_sources(model_files: &[pyo3::Py<NativeModelFile>]) -> Vec<ModelSource> {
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
    (model_files, files): (&[pyo3::Py<NativeModelFile>], &SemanticFiles),
    facts: &ProjectFacts,
) -> PyResult<()> {
    let sources: Vec<ModelSource> = model_sources(model_files);
    let models: Vec<LayerModel> = match layer_models(&sources) {
        Ok(models) => models,
        Err(unread) if unread.schema_bound => {
            let note: String = format!(
                "{SCHEMA_BOUND_NOTE_PREFIX}'{}'{SCHEMA_BOUND_NOTE_SUFFIX}\n",
                unread.name
            );
            return write_console(project_dir.py(), "stderr", &note);
        }
        Err(_) => return Ok(()),
    };
    let root: PathBuf = project_dir.extract()?;
    let text: String = project_text(&root)?;
    let setting: Option<TimeSpineSetting> =
        time_spine_setting((PROJECT_CONFIG_FILENAME, &text), &sources);
    if models.is_empty() && files.metrics.is_empty() && files.views.is_empty() && setting.is_none()
    {
        return Ok(());
    }
    let names: Vec<String> = resource_names(facts);
    let models: &[LayerModel] = &models;
    check_semantic_layer(models, files, (setting.as_ref(), &names))
        .map_err(|failure| failure_error(project_dir.py(), failure))
}

/// Each semantic file that declares a metric or view, with its text, in path order.
fn file_texts(declared: &SemanticFiles) -> Vec<(String, String)> {
    let paths: BTreeSet<&str> = declared
        .metrics
        .iter()
        .map(|metric| metric.path.as_str())
        .chain(declared.views.iter().map(|view| view.path.as_str()))
        .collect();
    declared
        .texts
        .iter()
        .filter(|(path, _)| paths.contains(path.as_str()))
        .cloned()
        .collect()
}

/// The `target/semantic.json` text of the project at `project_dir` with `model_files`, each model's relation read from `relations`; `None` when the project declares no semantics, or a model header's semantics don't read, which it notes on stderr.
pub(crate) fn semantic_text(
    project_dir: &Bound<'_, PyAny>,
    extra_paths: &[String],
    model_files: &[pyo3::Py<NativeModelFile>],
    relations: &HashMap<String, String>,
) -> PyResult<Option<String>> {
    let declared = semantic_declarations(project_dir, extra_paths)?;
    let sources: Vec<ModelSource> = model_sources(model_files);
    let models: Vec<LayerModel> = match layer_models(&sources) {
        Ok(models) => models,
        Err(unread) => {
            let note: String = format!(
                "{UNWRITTEN_NOTE_PREFIX}'{}'{UNWRITTEN_NOTE_SUFFIX}\n",
                unread.name
            );
            write_console(project_dir.py(), "stderr", &note)?;
            return Ok(None);
        }
    };
    let root: PathBuf = project_dir.extract()?;
    let spine: Option<TimeSpineSetting> =
        time_spine_setting((PROJECT_CONFIG_FILENAME, &project_text(&root)?), &sources);
    let files: Vec<(String, String)> = file_texts(&declared);
    if models.is_empty() && files.is_empty() && spine.is_none() {
        return Ok(None);
    }
    semantic_json(SemanticDocumentInput {
        models: &models,
        relations,
        files: &files,
        spine: spine.as_ref(),
    })
    .map(Some)
    .map_err(PyValueError::new_err)
}
