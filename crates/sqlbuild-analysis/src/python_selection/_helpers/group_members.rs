//! The nodes each job group member builds, and the written selector terms that reach them.

use std::collections::{BTreeMap, BTreeSet};

use crate::python_selection::_helpers::unified::{named_selection, run_selection};
use crate::python_selection::constants::{
    BUILT_SQL_KINDS, CHECK_KIND, SOURCE_RESOURCE, TAG_TERM_PREFIX,
};
use crate::python_selection::main::python_run_key::python_run_key;
use crate::python_selection::models::{RunSelection, SelectionContext};

/// A member: `(job, select terms, exclude terms)`.
pub(crate) type Member = (String, Vec<String>, Vec<String>);

#[cfg(test)]
thread_local! {
    /// Test-only: the selections this thread evaluated, the keys they built and the project validations it ran, a work count that runner speed can't change.
    pub(crate) static OVERLAP_WORK: std::cell::Cell<(usize, usize, usize)> = const { std::cell::Cell::new((0, 0, 0)) };
}

/// The sources no loader writes: every declaration of the name has no loader.
pub(crate) fn unmanaged_sources(sources: &[(String, Option<String>)]) -> BTreeSet<&str> {
    let managed: BTreeSet<&str> = sources
        .iter()
        .filter(|(_, loader)| loader.is_some())
        .map(|(name, _)| name.as_str())
        .collect();
    sources
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| !managed.contains(name))
        .collect()
}

/// Each key two or more `members` build, with the indexes of those members; a member whose selection fails is skipped.
pub(crate) fn shared_builders(
    context: &SelectionContext<'_>,
    unmanaged: &BTreeSet<&str>,
    members: &[Member],
) -> BTreeMap<String, Vec<usize>> {
    let mut builders: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, (_, select, exclude)) in members.iter().enumerate() {
        let Ok(selection) = run_selection(context, select, exclude) else {
            continue;
        };
        for key in built_keys(context, unmanaged, &selection) {
            builders.entry(key).or_default().push(index);
        }
    }
    builders.retain(|_, indexes| indexes.len() > 1);
    builders
}

/// One line per shared key naming each member that builds it and the terms that select it.
pub(crate) fn overlap_lines(
    context: &SelectionContext<'_>,
    (unmanaged, inherited): (&BTreeSet<&str>, &BTreeMap<(String, String), String>),
    (group, members): (&str, &[Member]),
    builders: &BTreeMap<String, Vec<usize>>,
) -> Vec<String> {
    let shared: BTreeSet<usize> = builders.values().flatten().copied().collect();
    let reached: BTreeMap<usize, BTreeMap<String, Vec<&str>>> = shared
        .into_iter()
        .map(|index| (index, key_terms(context, unmanaged, &members[index])))
        .collect();
    let mut lines: Vec<String> = Vec::new();
    for (key, indexes) in builders {
        let named: Vec<String> = indexes
            .iter()
            .map(|index| {
                let terms = reached[index].get(key).map_or(&[][..], Vec::as_slice);
                member_reason(&members[*index].0, terms, key, inherited)
            })
            .collect();
        lines.push(format!(
            "node {key} is built by {} members of job group {group}: {}",
            indexes.len(),
            named.join("; ")
        ));
    }
    lines
}

/// `<job> selects it by <terms>`, or the bare job when no single term reaches `key`.
fn member_reason(
    job: &str,
    terms: &[&str],
    key: &str,
    inherited: &BTreeMap<(String, String), String>,
) -> String {
    if terms.is_empty() {
        return job.to_owned();
    }
    let reasons: Vec<String> = terms
        .iter()
        .map(|term| term_reason(term, key, inherited))
        .collect();
    format!("{job} selects it by {}", reasons.join(" and "))
}

/// Each key `member`'s written select terms build on their own, after its excludes, with those terms in order.
fn key_terms<'a>(
    context: &SelectionContext<'_>,
    unmanaged: &BTreeSet<&str>,
    (_, select, exclude): &'a Member,
) -> BTreeMap<String, Vec<&'a str>> {
    let mut keys: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for term in select {
        let built: BTreeSet<String> = named_selection(context, std::slice::from_ref(term), exclude)
            .map(|selection| built_keys(context, unmanaged, &selection))
            .unwrap_or_default();
        for key in built {
            keys.entry(key).or_default().push(term);
        }
    }
    keys
}

/// The keys `selection` writes: models (snapshots included), seeds, loads, Python assets and the sources loaders write.
fn built_keys(
    context: &SelectionContext<'_>,
    unmanaged: &BTreeSet<&str>,
    selection: &RunSelection,
) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = selection
        .sql_keys
        .iter()
        .filter(|(kind, name)| match kind.as_str() {
            SOURCE_RESOURCE => !unmanaged.contains(name.as_str()),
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
    #[cfg(test)]
    OVERLAP_WORK.with(|work| {
        let (selections, built, validations) = work.get();
        work.set((selections + 1, built + keys.len(), validations));
    });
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
