//! The settings each selected node takes from the jobs it is selected through.

use std::collections::BTreeMap;

use crate::assembly::project::types::ObjectKey;
use crate::graph::models::ProjectGraph;
use crate::job_settings::_helpers::node_values::node_values;
use crate::job_settings::_helpers::selection::node_jobs;
use crate::job_settings::errors::{JobSettingConflict, NodeJobSettingsError};
use crate::job_settings::main::setting_scope::setting_scope;
use crate::job_settings::models::{DeclaredRun, NodeJobSettings, PythonNodeJobs, SettingScope};
use crate::job_settings::types::TokenNodes;

/// Each node's named jobs, the settings they give it, and their limits; a check runs with the nodes it checks and takes their jobs. Every conflicting node is reported at once.
pub(crate) fn node_job_settings(
    graph: &ProjectGraph,
    selection: (&[String], &[String]),
    (declared, python): (&BTreeMap<String, DeclaredRun>, &PythonNodeJobs),
    token_nodes: TokenNodes<'_>,
) -> Result<NodeJobSettings, NodeJobSettingsError> {
    let mut result = NodeJobSettings {
        node_jobs: node_jobs(graph, selection, declared, token_nodes)
            .map_err(NodeJobSettingsError::Selector)?,
        ..NodeJobSettings::default()
    };
    let mut check_jobs: Vec<(ObjectKey, Vec<String>)> = Vec::new();
    for (check, checked) in &python.checked {
        let mut jobs: Vec<String> = Vec::new();
        for job in checked
            .iter()
            .filter_map(|key| result.node_jobs.get(key))
            .flatten()
        {
            if !jobs.contains(job) {
                jobs.push(job.clone());
            }
        }
        if !jobs.is_empty() && !result.node_jobs.contains_key(check) {
            check_jobs.push((check.clone(), jobs));
        }
    }
    result.node_jobs.extend(check_jobs);
    let mut conflicts: Vec<JobSettingConflict> = Vec::new();
    for (key, jobs) in &result.node_jobs {
        let (values, retry) = match node_values(key, jobs, declared, python.own_retry.contains(key))
        {
            Ok(taken) => taken,
            Err(found) => {
                conflicts.extend(found);
                continue;
            }
        };
        if !values.is_empty() {
            result.values.insert(key.clone(), values);
        }
        if let Some(retry) = retry {
            result.retries.insert(key.clone(), retry);
        }
        for job in jobs {
            if let Some(DeclaredRun::Job { settings, .. }) = declared.get(job)
                && let Some(limit) = settings
                    .iter()
                    .find(|(name, _)| setting_scope(name) == SettingScope::JobLimit)
                    .and_then(|(_, value)| value.as_i64())
            {
                result.job_limits.insert(job.clone(), limit);
            }
        }
    }
    if !conflicts.is_empty() {
        return Err(NodeJobSettingsError::Conflict(every_conflict(conflicts)));
    }
    Ok(result)
}

/// One conflict naming each of `conflicts` on its own line, with each distinct help once.
fn every_conflict(conflicts: Vec<JobSettingConflict>) -> JobSettingConflict {
    let mut helps: Vec<String> = Vec::new();
    for conflict in &conflicts {
        if !helps.contains(&conflict.help) {
            helps.push(conflict.help.clone());
        }
    }
    JobSettingConflict {
        message: conflicts
            .into_iter()
            .map(|conflict| conflict.message)
            .collect::<Vec<String>>()
            .join("\n"),
        help: helps.join("\n"),
    }
}
