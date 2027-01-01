//! Whether an ad-hoc build reruns within the runs its selectors name, so `run.rerun` authorizes it in place of `run.adhoc`.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::runs::models::{PastRunResults, RerunFit, RunRequest};
use crate::runs::types::PastRuns;

/// The selector types that name a past run.
const RUN_SELECTOR_TYPES: [&str; 3] = ["run", "failed", "skipped"];

/// How an audit's node keys start; after it come its name and, for an attached audit, its target.
const AUDIT_PREFIX: &str = "audit:";

/// The only verb a rerun can be.
const RERUN_VERB: &str = "build";

/// The option that takes a past run's nodes without its settings; it changes nothing a rerun writes.
const NO_INHERIT_OPTION: &str = "--no-inherit";

/// Nodes outside the named runs listed in a refusal before the rest are counted.
const LISTED_NODES: usize = 10;

/// How `command`, frozen as `request`, fits a rerun of the `past` runs its selection names: any shape not recognised here goes beyond a rerun, so needs `run.adhoc`.
pub(crate) fn rerun_fit(
    command: &[String],
    (request, past): (&RunRequest, &PastRuns),
    beyond: &BTreeMap<Uuid, &'static str>,
) -> RerunFit {
    let mut tokens = command.iter().map(String::as_str);
    let verb = tokens.next().unwrap_or_default();
    let (mut selecting, mut options, mut unnamed) = (false, Vec::new(), Vec::new());
    let mut named_ids: BTreeSet<&str> = BTreeSet::new();
    for token in tokens {
        match token {
            "--select" | "-s" => selecting = true,
            "--exclude" => selecting = false,
            NO_INHERIT_OPTION => {}
            option if option.starts_with('-') => {
                selecting = false;
                options.push(option);
            }
            term if selecting => {
                let ids = run_ids(term);
                if ids.is_empty() {
                    unnamed.push(term);
                }
                named_ids.extend(ids);
            }
            _ => {}
        }
    }
    let named: Vec<(&String, &PastRunResults)> = past
        .iter()
        .filter(|(written, _)| named_ids.contains(written.as_str()))
        .collect();
    if named.is_empty() {
        return RerunFit::NotRerun;
    }
    let mut named_beyond: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (written, run) in &named {
        if let Some(why) = beyond.get(&run.run_id) {
            named_beyond.entry(why).or_default().push(written.as_str());
        }
    }
    if !named_beyond.is_empty() {
        let runs: Vec<String> = named_beyond
            .iter()
            .map(|(why, written)| format!("run {} was {why}", written.join(", ")))
            .collect();
        return RerunFit::Beyond(format!(
            "{}, and rerunning one needs run.adhoc",
            runs.join(", ")
        ));
    }
    if verb != RERUN_VERB {
        return RerunFit::Beyond(format!("a rerun is a build, not sqb {verb}"));
    }
    let added: Vec<&String> = added_settings(request, &named);
    if !options.is_empty() || !added.is_empty() {
        let shown: Vec<String> = if options.is_empty() {
            added
                .into_iter()
                .map(|name| format!("--{}", name.replace('_', "-")))
                .collect()
        } else {
            options.iter().map(|option| (*option).to_owned()).collect()
        };
        return RerunFit::Beyond(format!(
            "{} {} what a rerun writes",
            shown.join(", "),
            if shown.len() == 1 {
                "changes"
            } else {
                "change"
            }
        ));
    }
    if !unnamed.is_empty() {
        return RerunFit::Beyond(format!(
            "{} {} no run",
            unnamed.join(", "),
            if unnamed.len() == 1 { "names" } else { "name" }
        ));
    }
    let mut within: BTreeSet<&str> = BTreeSet::new();
    for (_, run) in &named {
        within.extend(run.selected.iter().map(|key| compared(key)));
        within.extend(run.failed.iter().map(|key| compared(key)));
        within.extend(run.skipped.iter().map(|key| compared(key)));
    }
    let outside: Vec<&str> = request
        .selection
        .iter()
        .map(String::as_str)
        .filter(|key| !within.contains(compared(key)))
        .collect();
    if outside.is_empty() {
        return RerunFit::Within;
    }
    let listed: Vec<&str> = outside.iter().take(LISTED_NODES).copied().collect();
    let more = outside.len() - listed.len();
    RerunFit::Beyond(format!(
        "{}{} {} not in the runs it names",
        listed.join(", "),
        if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        },
        if outside.len() == 1 { "was" } else { "were" }
    ))
}

/// The settings `request` froze that its named run didn't record with the same value, by name: a setting it started from, as its job's own or the run's window, repeats the run, so only these change what a rerun writes. Every setting counts when the selection names more than one run.
fn added_settings<'a>(
    request: &'a RunRequest,
    named: &[(&String, &PastRunResults)],
) -> Vec<&'a String> {
    let runs: BTreeSet<Uuid> = named.iter().map(|(_, run)| run.run_id).collect();
    let recorded = match (runs.len(), named.first()) {
        (1, Some((_, run))) => Some(&run.settings),
        _ => None,
    };
    request
        .settings
        .iter()
        .filter(|(name, value)| recorded.and_then(|settings| settings.get(*name)) != Some(*value))
        .map(|(name, _)| name)
        .collect()
}

/// The one past run `command`'s selectors name, when they name exactly one; a run named only in `--exclude` is not rerun, so doesn't count.
pub(crate) fn rerun_source(command: &[String], past: &PastRuns) -> Option<Uuid> {
    let mut selecting = false;
    let mut named: BTreeSet<Uuid> = BTreeSet::new();
    for token in command.iter().skip(1).map(String::as_str) {
        match token {
            "--select" | "-s" => selecting = true,
            "--exclude" => selecting = false,
            option if option.starts_with('-') => selecting = false,
            term if selecting => {
                for written in run_ids(term) {
                    if let Some(run) = past.get(written) {
                        named.insert(run.run_id);
                    }
                }
            }
            _ => {}
        }
    }
    let mut named = named.into_iter();
    match (named.next(), named.next()) {
        (Some(source), None) => Some(source),
        _ => None,
    }
}

/// A node key as reruns compare it: an audit by its name, whichever targets the run or the planner listed it under.
fn compared(key: &str) -> &str {
    let Some(name) = key.strip_prefix(AUDIT_PREFIX) else {
        return key;
    };
    name.find(':')
        .map_or(key, |end| &key[..AUDIT_PREFIX.len() + end])
}

/// The run IDs a selector term's intersected parts name with `run:`, `failed:` or `skipped:`.
fn run_ids(term: &str) -> Vec<&str> {
    term.split(',').filter_map(run_part_id).collect()
}

/// The run ID one intersected part names, with or without graph operators.
fn run_part_id(part: &str) -> Option<&str> {
    let (kind, id) = without_graph_operators(part).split_once(':')?;
    (!id.is_empty() && RUN_SELECTOR_TYPES.contains(&kind)).then_some(id)
}

/// A selector without its graph operators: `+`, `2+` before it and `+`, `+2` after it.
fn without_graph_operators(part: &str) -> &str {
    let digits = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    let part = match part.split_once('+') {
        Some((before, rest)) if digits(before) => rest,
        _ => part,
    };
    match part.rsplit_once('+') {
        Some((rest, after)) if digits(after) => rest,
        _ => part,
    }
}
