//! Every metric and semantic view of `project_dir`, or `DeclarationParseError` (D013).

use crate::discovery::_helpers::failures::raised::{
    failure_error, relative_read_error, stage_error,
};
use dagnet_discovery::tree::models::ProjectTree;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_discovery::semantic_files::main::semantic_files::semantic_files;
use sqlbuild_discovery::semantic_files::models::{SemanticFailure, SemanticFiles};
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
