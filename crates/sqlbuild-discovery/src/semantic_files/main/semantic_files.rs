//! Read every semantic file of a project, refusing a name declared twice.

use dagnet_discovery::tree::models::ProjectTree;

use crate::semantic_files::_helpers::files::{FirstSeen, collect, read_file, semantic_paths};
use crate::semantic_files::constants::SEMANTIC_DIRECTORY;
use crate::semantic_files::models::{SemanticFailure, SemanticFiles};

/// Every metric and view below `semantic/` or its first problem; none when `extra_paths` lists it.
pub fn semantic_files(
    tree: &ProjectTree,
    extra_paths: &[String],
) -> Result<SemanticFiles, SemanticFailure> {
    let mut files = SemanticFiles::default();
    let foreign: bool = extra_paths
        .iter()
        .any(|path| path.replace('\\', "/").trim_end_matches('/') == SEMANTIC_DIRECTORY);
    if foreign || !tree.is_dir(SEMANTIC_DIRECTORY) {
        return Ok(files);
    }
    let mut first_seen = FirstSeen::new();
    for path in semantic_paths(tree)? {
        let (text, file, names) = read_file(tree, &path)?;
        collect((&mut files, &mut first_seen), (&path, &text), (file, names))?;
        files.texts.push((path, text));
    }
    Ok(files)
}
