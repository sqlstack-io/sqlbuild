//! The jobs an ad-hoc build pins: which apply settings, what those settings are, and how a narrowed run keeps them.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::runs::constants::VARS_SETTING;
use crate::runs::models::{PinnedJob, RunRequest};

/// Keep each pinned job's nodes that `request` still selects; a job left with none stays named.
pub(crate) fn narrow_pinned_jobs(request: &mut RunRequest) {
    for job in request.jobs.values_mut() {
        job.selection.retain(|key| request.selection.contains(key));
    }
}

/// The build-wide settings a run applies: the command line's, then those its pinned jobs give; their variables merge by name, the command line's winning.
pub(crate) fn build_settings(
    (settings, job_settings): (&BTreeMap<String, Value>, &BTreeMap<String, Value>),
) -> BTreeMap<String, Value> {
    let mut effective: BTreeMap<String, Value> = job_settings.clone();
    for (name, value) in settings {
        match (effective.get_mut(name), value) {
            (Some(Value::Object(vars)), Value::Object(given)) if name == VARS_SETTING => {
                vars.extend(
                    given
                        .iter()
                        .map(|(name, value)| (name.clone(), value.clone())),
                );
            }
            _ => {
                effective.insert(name.clone(), value.clone());
            }
        }
    }
    effective
}

/// The pinned jobs that give `request` a setting the command line does not replace: to some of its nodes, or to the whole build.
pub(crate) fn applying_jobs(request: &RunRequest) -> Vec<(&String, &PinnedJob)> {
    request
        .jobs
        .iter()
        .filter(|(_, job)| gives_node_settings(request, job) || gives_build_settings(request, job))
        .collect()
}

/// Whether `job` keeps some of `request`'s nodes and sets a setting the command line leaves to it.
fn gives_node_settings(request: &RunRequest, job: &PinnedJob) -> bool {
    !job.selection.is_empty()
        && job
            .settings
            .keys()
            .any(|name| !request.settings.contains_key(name))
}

/// Whether `job` set one of the build-wide settings `request` takes from its jobs; its variables count less those the command line gives.
pub(crate) fn gives_build_settings(request: &RunRequest, job: &PinnedJob) -> bool {
    request.job_settings.iter().any(|(name, value)| {
        match (job.settings.get(name), request.settings.get(name)) {
            (Some(Value::Object(vars)), Some(Value::Object(given))) if name == VARS_SETTING => {
                let mut left = vars.clone();
                left.retain(|variable, _| !given.contains_key(variable));
                *value == Value::Object(left)
            }
            (setting, _) => setting == Some(value),
        }
    })
}

/// Every setting `request` applies anywhere: build-wide, then each applying job's own for its nodes.
pub(crate) fn applied_settings(request: &RunRequest) -> BTreeMap<String, Value> {
    let mut applied: BTreeMap<String, Value> =
        build_settings((&request.settings, &request.job_settings));
    for (_, job) in applying_jobs(request) {
        for (name, value) in &job.settings {
            if !request.settings.contains_key(name) && !applied.contains_key(name) {
                applied.insert(name.clone(), value.clone());
            }
        }
    }
    applied
}
