//! Freeze execution inputs from one published job or group in the caller's write transaction.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::declarations::models::JobDefinition;
use crate::runs::constants::FULL_REFRESH_SETTING;
use crate::runs::models::{RunCommand, RunKind, RunOrigin, RunRequest};
use crate::snapshots::main::write_sets::job_write_sets::job_write_sets;
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

pub(crate) async fn frozen_group_children(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, Vec<RunRequest>), ControlError> {
    let (transaction, mut frozen) = frozen_definitions(transaction, [request.snapshot_id]).await?;
    let definitions = frozen.take(request.snapshot_id);
    let definitions = definitions?;
    let group = request
        .job_key
        .as_ref()
        .and_then(|name| definitions.groups.get(name))
        .ok_or_else(|| ControlError::Invalid("group is absent from the pinned snapshot".into()))?;
    let selection_matches = if request.origin == RunOrigin::Rerun || request.narrowing.is_some() {
        request.selection.is_subset(&group.job.selection)
    } else {
        group.job.selection == request.selection
    };
    if !selection_matches || !request.write_set.is_empty() {
        return Err(ControlError::Invalid(
            "group scope differs from its pinned membership".into(),
        ));
    }
    let mut members: Vec<(&String, &JobDefinition)> = Vec::new();
    let mut scopes: Vec<(BTreeSet<String>, BTreeMap<String, Value>)> = Vec::new();
    for name in group.jobs.keys() {
        let job = &definitions.jobs[name];
        let selection: BTreeSet<_> = job
            .selection
            .intersection(&request.selection)
            .cloned()
            .collect();
        if selection.is_empty() {
            continue;
        }
        let mut settings = job.settings.clone();
        if let Some(full_refresh) = request.settings.get(FULL_REFRESH_SETTING) {
            settings.insert(FULL_REFRESH_SETTING.into(), full_refresh.clone());
        }
        members.push((name, job));
        scopes.push((selection, settings));
    }
    let listed: Vec<(&BTreeSet<String>, &BTreeMap<String, Value>)> = scopes
        .iter()
        .map(|(selection, settings)| (selection, settings))
        .collect();
    let (transaction, write_sets) =
        job_write_sets(transaction, request.snapshot_id, &listed).await?;
    let mut children: Vec<RunRequest> = Vec::with_capacity(members.len());
    let scoped = members.into_iter().zip(scopes).zip(write_sets);
    for (((name, job), (selection, settings)), write_set) in scoped {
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
            write_set,
            selection,
            settings,
            pools: job.pools.clone(),
            ..request.clone()
        });
    }
    Ok((transaction, children))
}
