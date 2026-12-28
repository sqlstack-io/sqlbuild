//! The YAML files below `sources/`, in folders too, outside scoped declaration trees.

use crate::_helpers::scoped_paths::is_in_scoped_declaration_tree;
use crate::yaml_files::_helpers::suffixes::python_suffix;
use crate::yaml_files::constants::{SOURCES_DIRECTORY, YAML_FILE_SUFFIXES};
use dagnet_discovery::tree::main::rglob::rglob;
use dagnet_discovery::tree::models::ProjectTree;
use dagnet_discovery::tree::models::StageFailure;

/// Every `.yml` or `.yaml` file at any depth below `sources/`, except declarations such as `_enums/`, in path order.
pub fn source_yaml_paths(tree: &ProjectTree) -> Result<Vec<String>, StageFailure> {
    Ok(rglob(tree, SOURCES_DIRECTORY, |entry| {
        YAML_FILE_SUFFIXES.contains(&python_suffix(&entry.name))
    })?
    .into_iter()
    .filter(|path| !is_in_scoped_declaration_tree(path))
    .collect())
}
