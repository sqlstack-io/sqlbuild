//! Freeze execution inputs from one published job or group, or the jobs an ad hoc group names, in the caller's write transaction.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::runs::_helpers::lifecycle::pinned_jobs::{build_settings, narrow_pinned_jobs};
use crate::runs::constants::FULL_REFRESH_SETTING;
use crate::runs::models::{RunCommand, RunRequest};
use crate::snapshots::main::write_sets::job_write_sets::job_write_sets;
use dagnet_server::runs::models::{RunKind, RunOrigin};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The group run `request`'s members: each job's nodes within the run's selection, plus the failed audits the run reruns alone in the members that ran them; a job with neither is left out. An ad hoc group's members build the nodes it froze for them that `request` still selects, with its command's settings and their job pinned to those nodes, as an ad hoc build of each job alone freezes it.
pub(crate) async fn frozen_group_children(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, Vec<RunRequest>), ControlError> {
    let (transaction, mut frozen) = frozen_definitions(transaction, [request.snapshot_id]).await?;
    let definitions = frozen.take(request.snapshot_id);
    let definitions = definitions?;
    let group = request
        .group_declaration(&definitions)
        .ok_or_else(|| ControlError::Invalid("group is absent from the pinned snapshot".into()))?;
    let adhoc = request.adhoc_group.as_deref();
    let pinned: BTreeSet<String> = match adhoc {
        Some(adhoc) => adhoc
            .members
            .values()
            .flat_map(|member| member.selection.iter().cloned())
            .collect(),
        None => group.job.selection.clone(),
    };
    let selection_matches = if request.origin == RunOrigin::Rerun || request.narrowing.is_some() {
        request.selection.is_subset(&pinned)
    } else {
        pinned == request.selection
    };
    if !selection_matches || !request.write_set.is_empty() {
        return Err(ControlError::Invalid(
            "group scope differs from its pinned membership".into(),
        ));
    }
    let mut effective: Vec<BTreeMap<String, serde_json::Value>> = Vec::new();
    let mut children: Vec<RunRequest> = Vec::new();
    for name in group.jobs.keys() {
        let job = definitions.jobs.get(name).ok_or_else(|| {
            ControlError::Invalid(format!("job {name} is absent from the pinned snapshot"))
        })?;
        let member = adhoc.and_then(|adhoc| adhoc.members.get(name));
        let own: Option<&BTreeSet<String>> = match adhoc {
            Some(_) => member.map(|member| &member.selection),
            None => Some(&job.selection),
        };
        let mut selection: BTreeSet<String> = own
            .map(|own| own.intersection(&request.selection).cloned().collect())
            .unwrap_or_default();
        selection.extend(
            request
                .member_audits
                .iter()
                .filter(|(_, jobs)| jobs.contains(name))
                .map(|(audit, _)| audit.clone()),
        );
        if selection.is_empty() {
            continue;
        }
        let (settings, jobs, job_settings) = match member {
            Some(member) => (
                request.settings.clone(),
                member.jobs.clone(),
                member.job_settings.clone(),
            ),
            None => {
                let mut settings = job.settings.clone();
                if let Some(full_refresh) = request.settings.get(FULL_REFRESH_SETTING) {
                    settings.insert(FULL_REFRESH_SETTING.into(), full_refresh.clone());
                }
                (settings, BTreeMap::new(), BTreeMap::new())
            }
        };
        effective.push(build_settings((&settings, &job_settings)));
        children.push(RunRequest {
            run_id: Uuid::new_v5(&request.run_id, name.as_bytes()),
            kind: RunKind::Job,
            command: RunCommand::Build,
            job_key: Some(name.clone()),
            parent_run_id: Some(request.run_id),
            rerun_of_run_id: request
                .rerun_of_run_id
                .map(|id| Uuid::new_v5(&id, name.as_bytes())),
            chain_run_id: request
                .chain_run_id
                .map(|id| Uuid::new_v5(&id, name.as_bytes())),
            write_set: BTreeSet::new(),
            named_sinks: request
                .named_sinks
                .intersection(&selection)
                .cloned()
                .collect(),
            selection,
            settings,
            job_concurrency_limits: job.job_concurrency_limits.clone(),
            narrowing: match adhoc {
                Some(_) => member.and_then(|member| member.narrowing.clone()),
                None => request.narrowing.clone(),
            },
            adhoc_group: None,
            member_audits: BTreeMap::new(),
            jobs,
            job_settings,
            ..request.clone()
        });
    }
    let jobs: Vec<_> = children
        .iter()
        .map(|child| &child.selection)
        .zip(&effective)
        .collect();
    let (transaction, sets) = job_write_sets(transaction, request.snapshot_id, &jobs).await?;
    for (child, set) in children.iter_mut().zip(sets) {
        child.write_set = set;
        narrow_pinned_jobs(child);
    }
    Ok((transaction, children))
}
