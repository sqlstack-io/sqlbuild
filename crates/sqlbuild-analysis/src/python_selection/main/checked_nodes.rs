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
    let key = |name: &str| Some(((*kinds.get(name)?).to_owned(), name.to_owned()));
    graph
        .upstream
        .iter()
        .filter(|(name, _)| kinds.get(name.as_str()) == Some(&CHECK_KIND))
        .map(|(name, deps)| {
            (
                (CHECK_KIND.to_owned(), name.clone()),
                deps.iter().filter_map(|dep| key(dep)).collect(),
            )
        })
        .collect()
}
