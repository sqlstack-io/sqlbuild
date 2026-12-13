//! Freeze execution inputs from one published job or group, or the jobs an ad hoc group names, in the caller's write transaction.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::runs::_helpers::lifecycle::pinned_jobs::{build_settings, narrow_pinned_jobs};
use crate::runs::constants::FULL_REFRESH_SETTING;
use crate::runs::models::{RunCommand, RunKind, RunOrigin, RunRequest};
use crate::snapshots::main::write_sets::job_write_sets::job_write_sets;
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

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
    let mut members = Vec::new();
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
        let effective = build_settings((&settings, &job_settings));
        members.push((
            name,
            job,
            member,
            (selection, settings),
            (jobs, job_settings),
            effective,
        ));
    }
    let listed: Vec<(&BTreeSet<String>, &BTreeMap<String, Value>)> = members
        .iter()
        .map(|(_, _, _, (selection, _), _, effective)| (selection, effective))
        .collect();
    let (transaction, write_sets) =
        job_write_sets(transaction, request.snapshot_id, &listed).await?;
    let mut children: Vec<RunRequest> = Vec::with_capacity(members.len());
    let scoped = members.into_iter().zip(write_sets);
    for ((name, job, member, (selection, settings), (jobs, job_settings), _), write_set) in scoped {
        let mut child = RunRequest {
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
            write_set,
            selection,
            settings,
            pools: job.pools.clone(),
            narrowing: match adhoc {
                Some(_) => member.and_then(|member| member.narrowing.clone()),
                None => request.narrowing.clone(),
            },
            adhoc_group: None,
            member_audits: BTreeMap::new(),
            jobs,
            job_settings,
            ..request.clone()
        };
        narrow_pinned_jobs(&mut child);
        children.push(child);
    }
    Ok((transaction, children))
}
