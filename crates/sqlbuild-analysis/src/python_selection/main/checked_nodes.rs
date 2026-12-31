//! The Python nodes each Python check checks.
use std::collections::BTreeMap;

use crate::assembly::project::types::ObjectKey;
use crate::python_selection::constants::CHECK_KIND;
use crate::python_selection::models::PythonSelectionGraph;

/// Each Python check's key in `graph` with the keys of the Python nodes it checks, which it runs with.
#[must_use]
pub fn checked_nodes(graph: &PythonSelectionGraph) -> BTreeMap<ObjectKey, Vec<ObjectKey>> {
    let kinds: BTreeMap<&str, &str> = graph
        .nodes
        .iter()
        .map(|node| (node.name.as_str(), node.kind.as_str()))
        .collect();
    let mut checked: BTreeMap<ObjectKey, Vec<ObjectKey>> = BTreeMap::new();
    for (name, deps) in &graph.upstream {
        if kinds.get(name.as_str()) != Some(&CHECK_KIND) {
            continue;
        }
        let mut nodes: Vec<ObjectKey> = Vec::new();
        for dep in deps {
            if let Some(kind) = kinds.get(dep.as_str()) {
                nodes.push(((*kind).to_owned(), dep.clone()));
            }
        }
        checked.insert((CHECK_KIND.to_owned(), name.clone()), nodes);
    }
    checked
}
