//! Clone and janitor jobs that could not run: an unknown or self clone origin, an uncloneable selection, or a place in a job group.

use std::collections::{BTreeMap, BTreeSet};

use dagnet_project::orchestration_files::models::FilePosition;
use sqlbuild_discovery::orchestration_files::models::{JobWorkFile, OrchestrationInventory};

use crate::project_snapshot::_helpers::snapshot::snapshot_declarations::declared_for;
use crate::project_snapshot::constants::CLONE_NODE_KINDS;

/// `path:line:column: ...` for each clone job whose origin is unknown or its own target, and each group that lists a clone or janitor job.
pub(crate) fn job_work_failures(
    inventory: &OrchestrationInventory,
    target: &str,
    known: &BTreeSet<String>,
) -> Vec<String> {
    let mut failures: Vec<String> = Vec::new();
    let mut kinds: BTreeMap<&str, &str> = BTreeMap::new();
    for (path, job) in &inventory.jobs {
        if !declared_for(&job.run.targets, target) {
            continue;
        }
        let name: &str = &job.run.name.value;
        let JobWorkFile::Clone { from, .. } = &job.work else {
            if matches!(job.work, JobWorkFile::Janitor(_)) {
                kinds.insert(name, "janitor");
            }
            continue;
        };
        kinds.insert(name, "clone");
        let FilePosition { line, column } = from.position;
        let problem: Option<String> = if from.value == target {
            Some(format!(
                "clone.from is '{target}', the target the job runs on; a clone copies from another target"
            ))
        } else if !known.contains(&from.value) {
            Some(format!("clone.from names unknown target '{}'", from.value))
        } else {
            None
        };
        failures.extend(
            problem.map(|problem| format!("{path}:{line}:{column}: job {name}: {problem}")),
        );
    }
    for (path, group) in &inventory.groups {
        if !declared_for(&group.run.targets, target) {
            continue;
        }
        for member in &group.jobs {
            if let Some(kind) = kinds.get(member.value.as_str()) {
                let FilePosition { line, column } = member.position;
                failures.push(format!(
                    "{path}:{line}:{column}: job group {}: {} is a {kind} job; only build jobs run in a group",
                    group.run.name.value, member.value
                ));
            }
        }
    }
    failures
}

/// Why a clone job's selection names nodes a clone cannot copy, naming the first few.
pub(crate) fn uncloneable(keys: &BTreeSet<String>) -> Option<String> {
    let refused: Vec<&str> = keys
        .iter()
        .map(String::as_str)
        .filter(|key| {
            key.split_once(':')
                .is_none_or(|(kind, _)| !CLONE_NODE_KINDS.contains(&kind))
        })
        .collect();
    let named: String = refused
        .iter()
        .take(3)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    let more: String = match refused.len() {
        0 => return None,
        1..=3 => String::new(),
        count => format!(" and {} more", count - 3),
    };
    Some(format!(
        "a clone copies models, seeds, sources and functions, not {named}{more}; exclude them"
    ))
}
