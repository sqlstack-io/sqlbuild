//! Find the group members that wait on each other, name a cycle among them, say why each waits, and link each member to the others as node paths with their text.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use sqlbuild_core::cli_text::models::CliStyle;

use crate::declarations::constants::SEED_KEY_PREFIX;
use crate::declarations::models::{
    GroupWaits, IndirectWait, JobGroupCycle, JobGroupDefinition, JobMember, MemberLineage,
    MemberLink, WaitReason,
};
use crate::snapshots::models::SnapshotInput;
use crate::store::errors::ControlError;

/// The most node paths a text line names before it counts the rest.
const SHOWN_PATHS: usize = 4;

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

/// Each node upstream of `to` through what each node reads and no member selects, with the node it was first reached from: the shortest paths down to `to`.
fn readers_toward<'a>(
    (input, selected): (&'a SnapshotInput, &BTreeSet<&str>),
    to: &'a str,
) -> BTreeMap<&'a str, &'a str> {
    let mut reader_of: BTreeMap<&'a str, &'a str> = BTreeMap::new();
    let mut queue: VecDeque<&'a str> = VecDeque::from([to]);
    while let Some(key) = queue.pop_front() {
        if key != to && selected.contains(key) {
            continue;
        }
        for upstream in upstream_keys(input, key) {
            if upstream != to && !reader_of.contains_key(upstream) {
                reader_of.insert(upstream, key);
                queue.push_back(upstream);
            }
        }
    }
    reader_of
}

/// The shortest path of node keys from `from` down to `to` over `reader_of`, as a wait reason links them; the two alone when lineage doesn't link them.
fn node_path(reader_of: &BTreeMap<&str, &str>, from: &str, to: &str) -> Vec<String> {
    let Some((&start, _)) = reader_of.get_key_value(from) else {
        return vec![from.to_owned(), to.to_owned()];
    };
    let mut path: Vec<String> = vec![start.to_owned()];
    let mut key: &str = start;
    while let Some(&reader) = reader_of.get(key) {
        path.push(reader.to_owned());
        key = reader;
    }
    path
}

/// `job`, with the paths of `reasons` that link it to `upstream`, each once.
fn link(
    lineage: (&SnapshotInput, &BTreeSet<&str>),
    job: &str,
    (reasons, upstream): (&[WaitReason], &str),
) -> MemberLink {
    let mut readers: BTreeMap<&str, BTreeMap<&str, &str>> = BTreeMap::new();
    let mut seen: BTreeSet<Vec<String>> = BTreeSet::new();
    let mut via: Vec<Vec<String>> = Vec::new();
    for reason in reasons
        .iter()
        .filter(|reason| reason.upstream_job == upstream)
    {
        let reader_of = readers
            .entry(reason.to_node.as_str())
            .or_insert_with(|| readers_toward(lineage, &reason.to_node));
        let path = node_path(reader_of, &reason.from_node, &reason.to_node);
        if seen.insert(path.clone()) {
            via.push(path);
        }
    }
    MemberLink {
        job: job.to_owned(),
        via,
    }
}

/// Members `member` reaches only through the members it waits for, each with the first of those, by name, that reaches it.
fn indirect_waits(jobs: &BTreeMap<String, BTreeSet<String>>, member: &str) -> Vec<IndirectWait> {
    let direct: BTreeSet<String> = jobs.get(member).cloned().unwrap_or_default();
    let mut through: BTreeMap<String, String> = BTreeMap::new();
    for first in &direct {
        let mut seen: BTreeSet<&String> = BTreeSet::new();
        let mut stack: Vec<&String> = jobs.get(first).into_iter().flatten().collect();
        while let Some(job) = stack.pop() {
            if job == member || !seen.insert(job) {
                continue;
            }
            if !direct.contains(job) {
                through.entry(job.clone()).or_insert_with(|| first.clone());
            }
            stack.extend(jobs.get(job).into_iter().flatten());
        }
    }
    through
        .into_iter()
        .map(|(job, through)| IndirectWait { job, through })
        .collect()
}

/// `member`'s waits with their node paths, the members it reaches through them, and the members waiting for it.
pub(crate) fn member_lineage(
    lineage: (&SnapshotInput, &BTreeSet<&str>),
    group: &JobGroupDefinition,
    member: &JobMember,
) -> MemberLineage {
    let own = (member.reasons.as_slice(), "");
    let mut feeds: Vec<MemberLink> = Vec::new();
    for (job, waits) in &group.jobs {
        if waits.contains(&member.job_key) {
            let reasons = group.wait_reasons.get(job).map_or(&[][..], Vec::as_slice);
            feeds.push(link(lineage, job, (reasons, &member.job_key)));
        }
    }
    let upstream = |jobs: &BTreeSet<String>| -> Vec<MemberLink> {
        jobs.iter()
            .map(|job| link(lineage, job, (own.0, job)))
            .collect()
    };
    MemberLineage {
        job: member.job_key.clone(),
        waits_for: upstream(&member.waits_for),
        indirectly_waits_for: indirect_waits(&group.jobs, &member.job_key),
        feeds,
        not_waited_for: upstream(&member.not_waited_for),
    }
}

/// A node key without its kind, as text names it.
fn short(key: &str) -> &str {
    key.split_once(':').map_or(key, |(_, name)| name)
}

/// `via` and the nodes each path goes through, a direct read by its upstream node alone; empty when none links them.
fn via_text(via: &[Vec<String>]) -> String {
    if via.is_empty() {
        return String::new();
    }
    let mut shown: Vec<String> = Vec::new();
    for path in via.iter().take(SHOWN_PATHS) {
        if let [from, _] = path.as_slice() {
            shown.push(short(from).to_owned());
        } else {
            let names: Vec<&str> = path.iter().map(|key| short(key)).collect();
            shown.push(names.join(" → "));
        }
    }
    if via.len() > SHOWN_PATHS {
        shown.push(format!("and {} more", via.len() - SHOWN_PATHS));
    }
    format!("via {}", shown.join(", "))
}

/// Each of `member`'s non-empty lists under its heading, one member a line with what links it.
pub(crate) fn member_text(member: &MemberLineage, style: CliStyle) -> String {
    let linked = |links: &[MemberLink]| -> Vec<(String, String)> {
        links
            .iter()
            .map(|link| (link.job.clone(), via_text(&link.via)))
            .collect()
    };
    let indirect: Vec<(String, String)> = member
        .indirectly_waits_for
        .iter()
        .map(|wait| (wait.job.clone(), format!("through {}", wait.through)))
        .collect();
    let sections = [
        ("waits for", linked(&member.waits_for)),
        ("indirectly waits for", indirect),
        ("feeds", linked(&member.feeds)),
        (
            "doesn't wait for (wait_for exclude)",
            linked(&member.not_waited_for),
        ),
    ];
    let mut text = String::new();
    for (heading, rows) in sections.iter().filter(|(_, rows)| !rows.is_empty()) {
        let width: usize = rows.iter().map(|(job, _)| job.len()).max().unwrap_or(0);
        text.push_str(&format!("  {}\n", style.section(heading)));
        for (job, detail) in rows {
            let line = format!("    {job:<width$}   {}", style.muted(detail));
            text.push_str(line.trim_end());
            text.push('\n');
        }
    }
    if text.is_empty() {
        text.push_str(&format!(
            "  {}\n",
            style.muted("waits for no other member, and none waits for it")
        ));
    }
    text
}
