//! Find the group members that wait on each other, name a cycle among them, and say why each waits.

use std::collections::{BTreeMap, BTreeSet};

use crate::declarations::constants::SEED_KEY_PREFIX;
use crate::declarations::models::{GroupWaits, JobGroupCycle};
use crate::snapshots::models::SnapshotInput;
use dagnet_store::store::errors::ControlError;

/// The members building the first nodes `name` reaches upstream, each with the edge that makes it wait.
pub(crate) fn member_waits(
    (name, selection): (&str, &BTreeSet<String>),
    deps: &BTreeMap<String, BTreeSet<String>>,
    owners: &BTreeMap<&str, BTreeSet<&str>>,
) -> BTreeMap<String, (String, String)> {
    let mut waits: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut pending: Vec<&str> = selection.iter().map(String::as_str).collect();
    while let Some(key) = pending.pop() {
        if !seen.insert(key) {
            continue;
        }
        for upstream in deps.get(key).into_iter().flatten() {
            if let Some(builders) = owners.get(upstream.as_str())
                && !builders.contains(name)
            {
                for owner in builders {
                    waits
                        .entry((*owner).to_owned())
                        .or_insert_with(|| (key.to_owned(), upstream.clone()));
                }
                continue;
            }
            if !seen.contains(upstream.as_str()) {
                pending.push(upstream);
            }
        }
    }
    waits
}

/// Groups of two or more members that each reach every other through waits, in name order.
pub(crate) fn strongly_connected(
    edges: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<BTreeSet<String>> {
    let reach = |start: &str| {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut pending: Vec<&str> = vec![start];
        while let Some(name) = pending.pop() {
            for next in edges.get(name).into_iter().flatten() {
                if seen.insert(next.clone()) {
                    pending.push(next);
                }
            }
        }
        seen
    };
    let reaches: BTreeMap<&str, BTreeSet<String>> = edges
        .keys()
        .map(|name| (name.as_str(), reach(name)))
        .collect();
    let mut components: Vec<BTreeSet<String>> = Vec::new();
    for (name, reached) in &reaches {
        if !reached.contains(*name) || components.iter().any(|done| done.contains(*name)) {
            continue;
        }
        components.push(
            reached
                .iter()
                .filter(|other| reaches[other.as_str()].contains(*name))
                .cloned()
                .collect(),
        );
    }
    components
}

/// Follow first waits inside `members`, all of which wait on each other, until a member repeats.
pub(crate) fn cycle_path<'a>(
    members: &'a BTreeSet<String>,
    edges: &'a BTreeMap<String, BTreeSet<String>>,
) -> Vec<&'a str> {
    let mut path: Vec<&str> = Vec::new();
    let mut current = members.iter().next().map(String::as_str);
    while let Some(name) = current {
        if let Some(start) = path.iter().position(|seen| *seen == name) {
            path.drain(..start);
            break;
        }
        path.push(name);
        current = edges
            .get(name)
            .and_then(|deps| deps.iter().find(|dep| members.contains(*dep)))
            .map(String::as_str);
    }
    path
}

/// The cycle through `path`, each wait with the node and upstream that cause it, and whether one reads a seed or shared node.
pub(crate) fn named_cycle(
    path: &[&str],
    reasons: &BTreeMap<(String, String), (String, String)>,
    owners: &BTreeMap<&str, BTreeSet<&str>>,
) -> JobGroupCycle {
    let mut waits: Vec<String> = Vec::new();
    let mut shared_read: bool = false;
    for (index, job) in path.iter().enumerate() {
        let dependency: &str = path[(index + 1) % path.len()];
        let (key, upstream) = &reasons[&((*job).to_owned(), dependency.to_owned())];
        waits.push(format!(
            "{job} waits for {dependency} ({key} reads {upstream})"
        ));
        shared_read = shared_read
            || upstream.starts_with(SEED_KEY_PREFIX)
            || owners
                .get(upstream.as_str())
                .is_some_and(|builders| builders.len() > 1);
    }
    JobGroupCycle {
        description: waits.join("; "),
        shared_read,
    }
}

/// A node's published `deps`, which for a source name the load or loader that fills it.
pub(crate) fn upstream_keys<'a>(input: &'a SnapshotInput, key: &str) -> Vec<&'a str> {
    input
        .nodes
        .get(key)
        .and_then(|node| node.definition.get("deps"))
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .collect()
}

/// The selected nodes upstream of `start`, a node no member selects, through other such nodes.
pub(crate) fn selected_upstream(
    input: &SnapshotInput,
    selected: &BTreeSet<&str>,
    start: &str,
) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut pending: Vec<&str> = upstream_keys(input, start);
    while let Some(key) = pending.pop() {
        if !seen.insert(key) {
            continue;
        }
        if selected.contains(key) {
            found.insert(key.to_owned());
        } else {
            pending.extend(upstream_keys(input, key));
        }
    }
    found
}

/// The group's waits by `lineage` without each member's `excluded` upstream members; an error names a member that excludes one it doesn't wait for, or one it would still wait for through another member.
pub(crate) fn excluded_waits(
    group: &str,
    lineage: BTreeMap<String, BTreeSet<String>>,
    excluded: &BTreeMap<String, BTreeSet<String>>,
) -> Result<GroupWaits, ControlError> {
    let mut waits: BTreeMap<String, BTreeSet<String>> = lineage.clone();
    let mut not_waited_for: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (member, names) in excluded {
        let Some(member_waits) = waits.get_mut(member) else {
            continue;
        };
        for name in names {
            if !member_waits.remove(name) {
                return Err(ControlError::Invalid(format!(
                    "group {group}: {member} excludes {name} in wait_for, but reads nothing {name} builds; remove it from the list"
                )));
            }
        }
        if !names.is_empty() {
            not_waited_for.insert(member.clone(), names.clone());
        }
    }
    for (member, names) in &not_waited_for {
        let mut ancestors: BTreeSet<&str> = BTreeSet::new();
        let mut pending: Vec<&str> = waits[member].iter().map(String::as_str).collect();
        while let Some(upstream) = pending.pop() {
            if ancestors.insert(upstream) {
                pending.extend(waits[upstream].iter().map(String::as_str));
            }
        }
        if let Some(name) = names.iter().find(|name| ancestors.contains(name.as_str())) {
            return Err(ControlError::Invalid(format!(
                "group {group}: {member} excludes {name} in wait_for, but still waits for it through the members it does wait for; exclude those too or keep waiting for {name}"
            )));
        }
    }
    Ok(GroupWaits {
        lineage,
        waits,
        not_waited_for,
    })
}
