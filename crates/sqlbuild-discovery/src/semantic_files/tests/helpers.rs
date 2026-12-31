use dagnet_discovery::tree::models::ProjectTree;

use crate::models::{DiscoveryFailure, FailureKind};

use crate::semantic_files::main::semantic_files::semantic_files;
use crate::semantic_files::models::{Declared, SemanticFailure, SemanticFiles};
use dagnet_project::orchestration_files::models::FilePosition;

fn read_project(
    files: &[(&str, &str)],
    extra_paths: &[String],
) -> Result<SemanticFiles, SemanticFailure> {
    let directory = tempfile::tempdir().expect("temporary project");
    for (path, text) in files {
        let path = directory.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folders");
        std::fs::write(path, text).expect("file");
    }
    semantic_files(&ProjectTree::new(directory.path()), extra_paths)
}

/// The metrics and views of a project holding `files`, with `extra_paths` listed in its config.
pub(super) fn read_files(files: &[(&str, &str)], extra_paths: &[&str]) -> SemanticFiles {
    read_project(files, &strings(extra_paths)).expect("valid semantic files")
}

/// Why a project holding `files` cannot be read.
pub(super) fn read_failure(files: &[(&str, &str)]) -> SemanticFailure {
    read_project(files, &[]).expect_err("invalid semantic files")
}

/// A `D013` declaration failure with `message` and `help`.
pub(super) fn declaration_failure(message: &str, help: Option<&str>) -> SemanticFailure {
    SemanticFailure::Declaration(DiscoveryFailure {
        kind: FailureKind::Declaration,
        message: message.to_owned(),
        help: help.map(str::to_owned),
    })
}

/// `entry` named `name` at `(line, column)` of the file at `path`.
pub(super) fn declared<T>(
    path: &str,
    (name, line, column): (&str, usize, usize),
    entry: T,
) -> Declared<T> {
    Declared {
        path: path.to_owned(),
        name: name.to_owned(),
        position: FilePosition { line, column },
        entry,
    }
}

/// Each string of `items`, owned.
pub(super) fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}
