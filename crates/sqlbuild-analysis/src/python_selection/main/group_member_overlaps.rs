//! Find the nodes that more than one member of a job group builds, with the written selector terms that reach each one.

use std::collections::{BTreeMap, BTreeSet};

use crate::python_selection::_helpers::unified::{node_selection, run_selection};
use crate::python_selection::constants::{
    BUILT_SQL_KINDS, CHECK_KIND, OVERLAP_HINT, SOURCE_RESOURCE, TAG_TERM_PREFIX,
};
use crate::python_selection::main::python_run_key::python_run_key;
use crate::python_selection::models::{
    PythonSelectionGraph, RunSelection, SelectionContext, SqlSelectionGraph,
};

/// One line per node that two or more `members` build, naming each member and the terms that select the node, then the fix; `None` when every node has one builder.
///
/// A member is `(job, select terms, exclude terms)`; one whose selection fails is left out, as its own selector error reports it.
/// Functions, tests, audits, checks and sources no loader writes don't count. `inherited` names the config table that gave
/// a model a tag its header doesn't declare, such as `[path_defaults."marts"]`, keyed by `(node key, tag)`.
pub fn group_member_overlaps(
    (sql, python): (SqlSelectionGraph<'_>, &PythonSelectionGraph),
    group: &str,
    members: &[(String, Vec<String>, Vec<String>)],
    inherited: &BTreeMap<(String, String), String>,
) -> Option<String> {
    let context = SelectionContext::new(sql, python);
    let mut builders: BTreeMap<String, BTreeMap<&str, Vec<String>>> = BTreeMap::new();
    for (job, select, exclude) in members {
        let Ok(selection) = run_selection(&context, select, exclude) else {
            continue;
        };
        let terms: Vec<(&String, BTreeSet<String>)> = select
            .iter()
            .map(|term| {
                let reached = node_selection(&context, std::slice::from_ref(term), exclude)
                    .map(|selection| built_keys(&context, &selection))
                    .unwrap_or_default();
                (term, reached)
            })
            .collect();
        for key in built_keys(&context, &selection) {
            let reasons: Vec<String> = terms
                .iter()
                .filter(|(_, reached)| reached.contains(&key))
                .map(|(term, _)| term_reason(term, &key, inherited))
                .collect();
            builders.entry(key).or_default().insert(job, reasons);
        }
    }
    let lines: Vec<String> = builders
        .iter()
        .filter(|(_, jobs)| jobs.len() > 1)
        .map(|(key, jobs)| {
            let named: Vec<String> = jobs
                .iter()
                .map(|(job, reasons)| {
                    if reasons.is_empty() {
                        return (*job).to_owned();
                    }
                    format!("{job} selects it by {}", reasons.join(" and "))
                })
                .collect();
            format!(
                "node {key} is built by {} members of job group {group}: {}",
                jobs.len(),
                named.join("; ")
            )
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some([lines, vec![OVERLAP_HINT.to_owned()]].concat().join("\n"))
}

/// The keys `selection` writes: models (snapshots included), seeds, loads, Python assets and the sources loaders write.
fn built_keys(context: &SelectionContext<'_>, selection: &RunSelection) -> BTreeSet<String> {
    let unmanaged = |source: &str| {
        let loaders: Vec<&Option<String>> = context
            .sql
            .sources
            .iter()
            .filter(|(name, _)| name == source)
            .map(|(_, loader)| loader)
            .collect();
        !loaders.is_empty() && loaders.iter().all(|loader| loader.is_none())
    };
    let mut keys: BTreeSet<String> = selection
        .sql_keys
        .iter()
        .filter(|(kind, name)| match kind.as_str() {
            SOURCE_RESOURCE => !unmanaged(name),
            kind => BUILT_SQL_KINDS.contains(&kind),
        })
        .map(|(kind, name)| format!("{kind}:{name}"))
        .collect();
    for name in &selection.python_node_names {
        let Some(node) = context.nodes.node(name) else {
            continue;
        };
        if node.kind != CHECK_KIND {
            keys.insert(python_run_key(context.sql.sources, (&node.kind, name)));
        }
    }
    keys
}

/// The written term, with the config table a `tag:` term's tag comes from when the node inherits it.
fn term_reason(term: &str, key: &str, inherited: &BTreeMap<(String, String), String>) -> String {
    let from = term
        .strip_prefix(TAG_TERM_PREFIX)
        .and_then(|tag| inherited.get(&(key.to_owned(), tag.to_owned())));
    match from {
        Some(table) => format!("{term} (inherited from {table})"),
        None => term.to_owned(),
    }
}
