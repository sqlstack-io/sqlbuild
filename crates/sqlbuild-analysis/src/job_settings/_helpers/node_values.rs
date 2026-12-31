//! The node-level settings and retry one node takes from the jobs it is selected through.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::assembly::project::types::ObjectKey;
use crate::definition_changes::constants::PYTHON_NODE_KINDS;
use crate::job_settings::constants::{CHECK_RETRY_CONFLICT_HELP, JOB_SETTINGS, RETRY_SETTING};
use crate::job_settings::errors::JobSettingConflict;
use crate::job_settings::main::conflict_help::conflict_help;
use crate::job_settings::models::{DeclaredRun, JobRetry, SettingScope};
use crate::python_selection::constants::{CHECK_KIND, LOADER_KIND};
use dagnet_project::orchestration_files::main::resolve_retry::resolve_retry;

/// One node's settings, and its retry, each from whichever of its jobs sets it.
pub(crate) type NodeValues = (BTreeMap<String, Json>, Option<JobRetry>);

fn conflict(
    key: &ObjectKey,
    (first, second): (&str, &str),
    setting: &str,
    values: (String, String),
) -> JobSettingConflict {
    JobSettingConflict {
        message: format!(
            "{}:{} is selected through jobs {first} and {second}, which set {setting} differently \
             ({} and {})",
            key.0, key.1, values.0, values.1
        ),
        help: conflict_help(setting),
    }
}

fn shown(retry: JobRetry) -> String {
    format!(
        "{} attempts, {}s apart",
        retry.attempts, retry.delay_seconds
    )
}

/// The settings `jobs` give `key`; two jobs giving it different values of one setting conflict, and every such setting is reported. A loader takes no retry, and a node with its own retry policy (`own_retry`) keeps it whatever its jobs set.
pub(crate) fn node_values(
    key: &ObjectKey,
    jobs: &[String],
    declared: &BTreeMap<String, DeclaredRun>,
    own_retry: bool,
) -> Result<NodeValues, Vec<JobSettingConflict>> {
    let python: bool = PYTHON_NODE_KINDS.contains(&key.0.as_str());
    let node_settings: Vec<&str> = JOB_SETTINGS
        .iter()
        .filter(|spec| spec.scope == SettingScope::Node && (spec.python_nodes || !python))
        .map(|spec| spec.name)
        .collect();
    let mut values: BTreeMap<String, (&String, &Json)> = BTreeMap::new();
    let mut conflicts: Vec<JobSettingConflict> = Vec::new();
    for job in jobs {
        let Some(DeclaredRun::Job { settings, .. }) = declared.get(job) else {
            continue;
        };
        for &setting in &node_settings {
            let Some(value) = settings.get(setting) else {
                continue;
            };
            match values.get(setting) {
                Some((other, seen)) if *seen != value => {
                    let shown_values = (seen.to_string(), value.to_string());
                    conflicts.push(conflict(key, (other, job), setting, shown_values));
                }
                Some(_) => {}
                None => {
                    values.insert(setting.to_owned(), (job, value));
                }
            }
        }
    }
    let job_retries = jobs.iter().filter_map(|job| match declared.get(job) {
        Some(DeclaredRun::Job {
            retry: Some(retry), ..
        }) => Some((job.as_str(), Some(*retry))),
        _ => None,
    });
    let retry: Option<JobRetry> =
        match resolve_retry(own_retry.then_some(None), job_retries, key.0 != LOADER_KIND) {
            Ok(resolved) => resolved.and_then(|(_, retry)| retry),
            Err(pairs) => {
                conflicts.extend(pairs.into_iter().map(|((first, seen), (job, own))| {
                    let shown_values = (
                        seen.map_or_else(String::new, shown),
                        own.map_or_else(String::new, shown),
                    );
                    let mut found = conflict(key, (first, job), RETRY_SETTING, shown_values);
                    if key.0 == CHECK_KIND {
                        CHECK_RETRY_CONFLICT_HELP.clone_into(&mut found.help);
                    }
                    found
                }));
                None
            }
        };
    if !conflicts.is_empty() {
        return Err(conflicts);
    }
    let values: BTreeMap<String, Json> = values
        .into_iter()
        .map(|(name, (_, value))| (name, value.clone()))
        .collect();
    Ok((values, retry))
}
