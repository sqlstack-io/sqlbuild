//! A build whose selection resolves to a job group: one group, alone or narrowed, splits into one build per member, as the group's run builds them; any other selection holding a group builds groups merged. A rerun of a group run's failures also reruns each failed singular audit the filter selects in the members that ran it, placed as the launch places it. A build naming only jobs runs them as an ad hoc group.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;
use sqlbuild_core::text::main::glob_match::glob_match;
use sqlbuild_orchestration::adhoc_groups::models::NamedJob;
use sqlbuild_orchestration::declarations::main::groups::group_wait_graph::group_wait_graph;
use sqlbuild_orchestration::runs::main::requests::place_member_audits::place_member_audits;
use sqlbuild_orchestration::runs::models::RunNarrowing;
use sqlbuild_orchestration::runs::types::{JobGroupBuild, PastRuns};
use sqlbuild_selector_syntax::selector::constants::{AUDIT_KIND, JOB_GROUP_KIND};
use sqlbuild_selector_syntax::selector::main::parse_selector::parse_selector;
use sqlbuild_selector_syntax::selector::models::ParsedSelector;

use crate::adhoc::_helpers::planner::{command_parts, selected_keys};
use crate::adhoc::_helpers::publication::IndexedPublication;
use crate::adhoc::constants::{
    BUILD_VERB, GLOB_CHARACTERS, JOB_SELECTOR, NAME_SELECTOR, SELECT_FLAG, SELECTOR_INTERSECTION,
    SHORT_SELECT_FLAG,
};

/// A command's selection as group detection reads it, or why the command is refused.
struct Selection {
    verb: String,
    /// Distinct select tokens: `--select` and positional ones, split at whitespace.
    select: Vec<String>,
    exclude: Vec<String>,
    settings: BTreeMap<String, Json>,
}

fn selection_of(command: &[String]) -> Result<Selection, String> {
    let (verb, mut selectors, settings) = command_parts(command)?;
    let mut select: Vec<String> = Vec::new();
    let written = selectors.remove("select").unwrap_or_default().into_iter();
    let positional = selectors.remove("positional_select").unwrap_or_default();
    for token in written.chain(positional) {
        for token in token.split_whitespace() {
            if !select.iter().any(|known| known == token) {
                select.push(token.to_owned());
            }
        }
    }
    let exclude: Vec<String> = selectors.remove("exclude").unwrap_or_default();
    Ok(Selection {
        verb,
        select,
        exclude,
        settings,
    })
}

/// The jobs and job groups one selector part resolves through: `job:` or `job_group:` with a name or glob, or a bare name no SQL node has; a Python node sharing the name doesn't count, since a build without Python resolves it to the job.
fn part_jobs(publication: &IndexedPublication, part: &str) -> BTreeSet<String> {
    let Ok(ParsedSelector::Kind { kind, value, .. }) = parse_selector(part) else {
        return BTreeSet::new();
    };
    let groups = &publication.jobs.groups;
    let jobs = publication.jobs.selections.keys();
    let jobs = jobs.chain(groups.keys());
    let pattern: bool = value.contains(GLOB_CHARACTERS);
    if kind == JOB_SELECTOR || kind == JOB_GROUP_KIND {
        return jobs
            .filter(|job| groups.contains_key(*job) == (kind == JOB_GROUP_KIND))
            .filter(|job| **job == value || (pattern && glob_match(job, &value)))
            .cloned()
            .collect();
    }
    let unknown_name: bool = kind == NAME_SELECTOR
        && !pattern
        && !publication
            .graph
            .names
            .iter()
            .any(|(name, _)| *name == value);
    jobs.filter(|job| unknown_name && **job == value)
        .cloned()
        .collect()
}

/// The singular audits the filter around the group, `parts` but the group's own, selects with `exclude`, as the launch reads them; none when the filter is the group alone or its selectors don't resolve, which planning reports.
fn filter_audits(
    publication: &IndexedPublication,
    (parts, named): (&[&str], usize),
    exclude: &[String],
) -> Vec<String> {
    let filter: Vec<&str> = parts
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != named)
        .map(|(_, part)| *part)
        .collect();
    if filter.is_empty() {
        return Vec::new();
    }
    let select = [filter.join(&SELECTOR_INTERSECTION.to_string())];
    selected_keys(publication, &select, exclude, true)
        .unwrap_or_default()
        .into_iter()
        .filter(|(kind, _)| kind == AUDIT_KIND)
        .map(|(_, name)| format!("{AUDIT_KIND}:{name}"))
        .filter(|key| singular_audit(publication, key))
        .collect()
}

/// Whether the publication holds `key` as a singular audit, which reads models but gates none; an attached audit fails its model, which the rerun selects.
fn singular_audit(publication: &IndexedPublication, key: &str) -> bool {
    let name = key
        .strip_prefix(AUDIT_KIND)
        .and_then(|name| name.strip_prefix(':'));
    name.and_then(|name| publication.audits.get(name))
        .is_some_and(|keys| keys.iter().all(|published| published == key))
}

/// `--select <audit>` for each of `audits`.
fn select_flags(audits: &[String]) -> Vec<String> {
    audits
        .iter()
        .flat_map(|audit| [SELECT_FLAG.to_owned(), audit.clone()])
        .collect()
}

/// How `command` builds the job groups its selection resolves to; `None` when it is no build or resolves to no group.
pub(crate) fn grouped_build(
    publication: &IndexedPublication,
    command: &[String],
    past: &PastRuns,
) -> Result<Option<JobGroupBuild>, String> {
    let selection = selection_of(command)?;
    if selection.verb != BUILD_VERB {
        return Ok(None);
    }
    let groups_in = |jobs: &BTreeSet<String>| -> BTreeSet<String> {
        jobs.iter()
            .filter(|job| publication.jobs.groups.contains_key(*job))
            .cloned()
            .collect()
    };
    let mut groups: BTreeSet<String> = BTreeSet::new();
    let mut grouped_parts: usize = 0;
    let mut beside_jobs: bool = false;
    for part in selection
        .select
        .iter()
        .flat_map(|token| token.split(SELECTOR_INTERSECTION))
    {
        let jobs: BTreeSet<String> = part_jobs(publication, part);
        let found: BTreeSet<String> = groups_in(&jobs);
        grouped_parts += usize::from(!found.is_empty());
        beside_jobs |= !found.is_empty() && found.len() < jobs.len();
        groups.extend(found);
    }
    if groups.is_empty() {
        return named_jobs(publication, command, &selection);
    }
    let merged = || {
        Ok(Some(JobGroupBuild::Merged(
            groups.iter().cloned().collect(),
        )))
    };
    let groups_found: Vec<&String> = groups.iter().collect();
    let ([token], [group], 1, false) = (
        selection.select.as_slice(),
        groups_found.as_slice(),
        grouped_parts,
        beside_jobs,
    ) else {
        return merged();
    };
    let parts: Vec<&str> = token.split(SELECTOR_INTERSECTION).collect();
    let Some(named) = parts
        .iter()
        .position(|part| !groups_in(&part_jobs(publication, part)).is_empty())
    else {
        return merged();
    };
    if parts[named].starts_with('+') || parts[named].ends_with('+') {
        return merged();
    }
    let members: &[String] = &publication.jobs.groups[*group];
    let audits = place_member_audits(
        &filter_audits(publication, (&parts, named), &selection.exclude),
        (group, members),
        past,
    )?;
    let mut commands: Vec<(String, Vec<String>)> = Vec::new();
    for member in members {
        let mut alone: Vec<String> = parts.iter().map(|part| (*part).to_owned()).collect();
        alone[named] = format!("{JOB_SELECTOR}:{member}");
        let alone: String = alone.join(&SELECTOR_INTERSECTION.to_string());
        let ran: Vec<String> = audits
            .iter()
            .filter(|(_, jobs)| jobs.contains(member))
            .map(|(audit, _)| audit.clone())
            .collect();
        let argv: Vec<String> = command
            .iter()
            .flat_map(|argument| match argument.strip_suffix(token.as_str()) {
                Some(flag)
                    if flag.is_empty() || flag.ends_with('=') || flag == SHORT_SELECT_FLAG =>
                {
                    std::iter::once(format!("{flag}{alone}"))
                        .chain(select_flags(&ran))
                        .collect()
                }
                _ => vec![argument.clone()],
            })
            .collect();
        let Ok(rewritten) = selection_of(&argv) else {
            return merged();
        };
        let expected: Vec<String> = std::iter::once(alone.clone()).chain(ran).collect();
        if rewritten.select != expected
            || rewritten.exclude != selection.exclude
            || rewritten.settings != selection.settings
        {
            return merged();
        }
        let selects = selected_keys(publication, &rewritten.select, &selection.exclude, true)
            .map_or(true, |keys| !keys.is_empty());
        if selects {
            commands.push((member.clone(), argv));
        }
    }
    Ok(Some(JobGroupBuild::Members((*group).clone(), commands)))
}

/// A build naming only jobs, each select token one `job:` part and any narrowing, as the members of the ad hoc group it runs as, in the order they run; a node two jobs select belongs to the first. `None` when it also selects something else, names a job twice, names none that selects a node, or its jobs wait on each other, so it stays one ad hoc build.
fn named_jobs(
    publication: &IndexedPublication,
    command: &[String],
    selection: &Selection,
) -> Result<Option<JobGroupBuild>, String> {
    let mut named: Vec<(String, String, Vec<String>)> = Vec::new();
    for token in &selection.select {
        let parts: Vec<&str> = token.split(SELECTOR_INTERSECTION).collect();
        let found: Vec<(usize, BTreeSet<String>)> = parts
            .iter()
            .enumerate()
            .map(|(index, part)| (index, part_jobs(publication, part)))
            .filter(|(_, jobs)| !jobs.is_empty())
            .collect();
        let [(at, jobs)] = found.as_slice() else {
            return Ok(None);
        };
        if parts[*at].starts_with('+') || parts[*at].ends_with('+') {
            return Ok(None);
        }
        let narrowing: Vec<String> = (parts.iter().enumerate())
            .filter(|(index, _)| index != at)
            .map(|(_, part)| (*part).to_owned())
            .collect();
        for job in jobs {
            if named.iter().any(|(known, _, _)| known == job) {
                return Ok(None);
            }
            let alone: Vec<String> = std::iter::once(format!("{JOB_SELECTOR}:{job}"))
                .chain(narrowing.iter().cloned())
                .collect();
            let alone: String = alone.join(&SELECTOR_INTERSECTION.to_string());
            named.push((job.clone(), alone, narrowing.clone()));
        }
    }
    let kept: Vec<String> = without_selection(command, &selection.select);
    let mut members: Vec<NamedJob> = Vec::new();
    for (job, alone, narrowing) in named {
        let mut argv: Vec<String> = kept.clone();
        argv.extend([SELECT_FLAG.to_owned(), alone.clone()]);
        let Ok(rewritten) = selection_of(&argv) else {
            return Ok(None);
        };
        if rewritten.select != [alone.clone()]
            || rewritten.exclude != selection.exclude
            || rewritten.settings != selection.settings
        {
            return Ok(None);
        }
        let selects = selected_keys(publication, &rewritten.select, &selection.exclude, true)
            .map_or(true, |keys| !keys.is_empty());
        if !selects {
            continue;
        }
        let plan = publication
            .planned(&argv)
            .map_err(|refusal| format!("{job}: {refusal}"))?;
        let narrowed = !narrowing.is_empty() || !selection.exclude.is_empty();
        members.push(NamedJob {
            job,
            command: argv,
            selection: plan.selection,
            waits: BTreeSet::new(),
            narrowing: narrowed.then(|| RunNarrowing {
                select: Vec::from_iter(
                    (!narrowing.is_empty())
                        .then(|| narrowing.join(&SELECTOR_INTERSECTION.to_string())),
                ),
                exclude: selection.exclude.clone(),
            }),
        });
    }
    let deps: BTreeMap<String, BTreeSet<String>> = publication
        .resources
        .iter()
        .map(|resource| {
            (
                resource.key.clone(),
                resource.deps.iter().cloned().collect(),
            )
        })
        .collect();
    let Some(order) = wait_order(&members, &deps) else {
        return Ok(None);
    };
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut owned: Vec<NamedJob> = Vec::new();
    for index in order {
        let mut member = members[index].clone();
        member.selection = member.selection.difference(&taken).cloned().collect();
        taken.extend(member.selection.iter().cloned());
        if !member.selection.is_empty() {
            owned.push(member);
        }
    }
    let Some(order) = wait_order(&owned, &deps) else {
        return Ok(None);
    };
    let waits = group_wait_graph(&selections_of(&owned), &deps).edges;
    let ordered: Vec<NamedJob> = order
        .into_iter()
        .map(|index| NamedJob {
            waits: waits.get(&owned[index].job).cloned().unwrap_or_default(),
            ..owned[index].clone()
        })
        .collect();
    Ok((!ordered.is_empty()).then_some(JobGroupBuild::Jobs(ordered)))
}

fn selections_of(members: &[NamedJob]) -> BTreeMap<String, BTreeSet<String>> {
    members
        .iter()
        .map(|member| (member.job.clone(), member.selection.clone()))
        .collect()
}

/// The indexes of `members` in the order they run: each after the members building a node its nodes read, otherwise as named; `None` when some wait on each other.
fn wait_order(
    members: &[NamedJob],
    deps: &BTreeMap<String, BTreeSet<String>>,
) -> Option<Vec<usize>> {
    let waits = group_wait_graph(&selections_of(members), deps);
    if !waits.cycles.is_empty() {
        return None;
    }
    let mut order: Vec<usize> = Vec::new();
    let mut done: BTreeSet<String> = BTreeSet::new();
    while order.len() < members.len() {
        let next = (0..members.len()).find(|index| {
            !order.contains(index) && waits.edges[&members[*index].job].is_subset(&done)
        })?;
        order.push(next);
        done.insert(members[next].job.clone());
    }
    Some(order)
}

/// `command` without its select tokens and select flags, so one member's own selection can follow.
fn without_selection(command: &[String], select: &[String]) -> Vec<String> {
    let select: BTreeSet<&str> = select.iter().map(String::as_str).collect();
    command
        .iter()
        .enumerate()
        .filter(|(index, argument)| {
            *index == 0
                || !(argument.as_str() == SELECT_FLAG
                    || argument.as_str() == SHORT_SELECT_FLAG
                    || selects(flag_value(argument), &select))
        })
        .map(|(_, argument)| argument.clone())
        .collect()
}

/// A select flag's value when written `--select=<value>` or `-s<value>`; the argument itself otherwise.
fn flag_value(argument: &str) -> &str {
    argument
        .strip_prefix(&format!("{SELECT_FLAG}="))
        .or_else(|| argument.strip_prefix(SHORT_SELECT_FLAG))
        .filter(|value| !value.is_empty())
        .unwrap_or(argument)
}

/// Whether `text` holds one or more tokens, each of them one of the `select` tokens.
fn selects(text: &str, select: &BTreeSet<&str>) -> bool {
    let mut parts = text.split_whitespace().peekable();
    parts.peek().is_some() && parts.all(|part| select.contains(part))
}
