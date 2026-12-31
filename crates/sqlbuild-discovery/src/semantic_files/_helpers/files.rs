//! Find, read and collect semantic files, refusing a name declared twice.

use std::collections::BTreeMap;

use dagnet_discovery::tree::main::read_authored_text::read_authored_text;
use dagnet_discovery::tree::main::rglob::rglob;
use dagnet_discovery::tree::models::ProjectTree;

use crate::_helpers::file_positions::{position, positioned_failure};
use crate::models::FailureKind;
use crate::semantic_files::_helpers::read_semantic_file::{
    DeclaredNames, error_at, read_semantic_file,
};
use crate::semantic_files::constants::{
    METRIC_TABLE, NOT_TOML_HELP, SEMANTIC_DIRECTORY, SEMANTIC_FILE_SUFFIX, VIEW_TABLE,
};
use crate::semantic_files::models::{Declared, SemanticFailure, SemanticFile, SemanticFiles};
use dagnet_project::orchestration_files::errors::FileError;
use dagnet_project::orchestration_files::models::FilePosition;

/// Where each name was first declared, by table and name.
pub(crate) type FirstSeen = BTreeMap<(&'static str, String), String>;

/// `D013` at a file and position, with optional help.
fn failure(path: &str, error: FileError) -> SemanticFailure {
    SemanticFailure::Declaration(positioned_failure(FailureKind::Declaration, path, error))
}

fn file_failure(path: &str, message: String, help: Option<&str>) -> SemanticFailure {
    let error = FileError {
        message,
        position: FilePosition { line: 1, column: 1 },
        help: help.map(str::to_owned),
    };
    failure(path, error)
}

/// The `.toml` files below `semantic/`, sorted, skipping hidden ones and refusing any other file.
pub(crate) fn semantic_paths(tree: &ProjectTree) -> Result<Vec<String>, SemanticFailure> {
    let mut paths: Vec<String> = Vec::new();
    for path in rglob(tree, SEMANTIC_DIRECTORY, |entry| !entry.is_dir)? {
        if path.split('/').any(|part| part.starts_with('.')) {
            continue;
        }
        if !path.ends_with(SEMANTIC_FILE_SUFFIX) {
            let message = format!("{SEMANTIC_DIRECTORY}/ holds only {SEMANTIC_FILE_SUFFIX} files");
            return Err(file_failure(&path, message, Some(NOT_TOML_HELP)));
        }
        paths.push(path);
    }
    paths.sort();
    Ok(paths)
}

/// The text of the file at `path` and what it declares.
pub(crate) fn read_file(
    tree: &ProjectTree,
    path: &str,
) -> Result<(String, SemanticFile, DeclaredNames), SemanticFailure> {
    if tree.is_undecodable(path) {
        let message = "path is not valid UTF-8; rename it so SQLBuild can read it".to_owned();
        return Err(file_failure(path, message, None));
    }
    let text: String = read_authored_text(&tree.absolute(path)).map_err(|failure| {
        SemanticFailure::Unreadable {
            relative_path: path.to_owned(),
            failure,
        }
    })?;
    let (file, names) = read_semantic_file(&text).map_err(|error| failure(path, error))?;
    Ok((text, file, names))
}

/// Add one file's metrics and views to `files`, refusing a name an earlier file declared.
pub(crate) fn collect(
    (files, first_seen): (&mut SemanticFiles, &mut FirstSeen),
    (path, text): (&str, &str),
    (file, names): (SemanticFile, DeclaredNames),
) -> Result<(), SemanticFailure> {
    let mut positions: BTreeMap<(&'static str, String), FilePosition> = BTreeMap::new();
    for (kind, name, span) in names {
        if let Some(earlier) = first_seen.insert((kind, name.clone()), path.to_owned()) {
            let message = format!("{kind} '{name}' is declared twice");
            let error = FileError {
                help: Some(format!("{earlier} declares it first; keep one definition")),
                ..error_at(text, span.start, message)
            };
            return Err(failure(path, error));
        }
        positions.insert((kind, name), position(text, span.start));
    }
    let declared = |kind: &'static str, name: String| {
        let at: FilePosition = positions
            .get(&(kind, name.clone()))
            .copied()
            .unwrap_or(FilePosition { line: 1, column: 1 });
        (path.to_owned(), name, at)
    };
    files
        .metrics
        .extend(file.metric.into_iter().map(|(name, entry)| {
            let (path, name, position) = declared(METRIC_TABLE, name);
            Declared {
                path,
                name,
                position,
                entry,
            }
        }));
    files
        .views
        .extend(file.semantic_view.into_iter().map(|(name, entry)| {
            let (path, name, position) = declared(VIEW_TABLE, name);
            Declared {
                path,
                name,
                position,
                entry,
            }
        }));
    Ok(())
}
