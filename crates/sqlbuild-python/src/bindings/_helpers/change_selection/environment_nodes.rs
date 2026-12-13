//! Project-wide inputs compared outside the cached base snapshot: dependency and included files.

use pyo3::prelude::{PyResult, Python};
use sqlbuild_analysis::definition_changes::constants::{
    DEFINITION_ASPECT, DEPENDENCIES_KIND, INCLUDED_FILES_KIND, PROJECT_NODE_NAME,
};
use sqlbuild_analysis::definition_changes::main::definition_digest::definition_digest;
use sqlbuild_analysis::definition_changes::main::node_key::node_key;
use sqlbuild_analysis::definition_changes::models::{DefinitionSnapshot, NodeDefinition};
use sqlbuild_core::git_revisions::main::base_dependency_files::base_dependency_files;
use sqlbuild_core::git_revisions::main::base_included_files::base_included_files;
use sqlbuild_core::git_revisions::main::current_dependency_files::current_dependency_files;
use sqlbuild_core::git_revisions::main::current_included_files::current_included_files;
use sqlbuild_core::git_revisions::models::GitBase;

use crate::bindings::_helpers::change_selection::base_snapshot::git_error;

/// The project-wide inputs of one side: dependency files, and included files when any are named.
type Inputs = (Vec<(String, String)>, Option<Vec<(String, String)>>);

fn with_node(
    mut snapshot: DefinitionSnapshot,
    kind: &str,
    files: &[(String, String)],
) -> DefinitionSnapshot {
    let parts: Vec<&str> = files
        .iter()
        .flat_map(|(path, text)| [path.as_str(), text.as_str()])
        .collect();
    snapshot.nodes.insert(
        node_key(kind, PROJECT_NODE_NAME),
        NodeDefinition {
            kind: kind.to_owned(),
            name: PROJECT_NODE_NAME.to_owned(),
            aspects: [(DEFINITION_ASPECT.to_owned(), definition_digest(&parts))].into(),
            ..NodeDefinition::default()
        },
    );
    snapshot
}

fn add_inputs(
    snapshot: &DefinitionSnapshot,
    (dependencies, included): &Inputs,
) -> DefinitionSnapshot {
    let updated: DefinitionSnapshot = with_node(snapshot.clone(), DEPENDENCIES_KIND, dependencies);
    match included {
        Some(included) => with_node(updated, INCLUDED_FILES_KIND, included),
        None => updated,
    }
}

/// `snapshot` with the dependency files and the files under `included` of the base revision when
/// `from_base`, otherwise of the working tree.
pub(crate) fn with_dependencies(
    py: Python<'_>,
    (base, included, from_base): (&GitBase, &[String], bool),
    snapshot: &DefinitionSnapshot,
) -> PyResult<DefinitionSnapshot> {
    let (dependency_files, included_files) = if from_base {
        (
            base_dependency_files as fn(&GitBase) -> _,
            base_included_files as fn(&GitBase, &[String]) -> _,
        )
    } else {
        (
            current_dependency_files as fn(&GitBase) -> _,
            current_included_files as fn(&GitBase, &[String]) -> _,
        )
    };
    let inputs: Inputs = py
        .detach(|| {
            let files = (!included.is_empty())
                .then(|| included_files(base, included))
                .transpose()?;
            Ok((dependency_files(base)?, files))
        })
        .map_err(|error| git_error(py, error))?;
    Ok(add_inputs(snapshot, &inputs))
}
