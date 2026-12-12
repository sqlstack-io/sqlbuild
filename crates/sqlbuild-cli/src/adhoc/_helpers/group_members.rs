//! A build whose selection resolves to a job group: one group, alone or narrowed, splits into one build per member, as the group's run builds them; any other selection holding a group builds groups merged. A rerun of a group run's failures also reruns each failed singular audit the filter selects in the members that ran it, placed as the launch places it.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;
use sqlbuild_analysis::graph::constants::{AUDIT_KIND, JOB_GROUP_KIND};
use sqlbuild_analysis::graph::main::parse_selector::parse_selector;
use sqlbuild_analysis::graph::models::ParsedSelector;
use sqlbuild_core::text::main::glob_match::glob_match;
use sqlbuild_orchestration::runs::main::requests::place_member_audits::place_member_audits;
use sqlbuild_orchestration::runs::types::{JobGroupBuild, PastRuns};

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
        return Ok(None);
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
