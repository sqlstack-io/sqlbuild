//! Freeze execution inputs from one published job or group, or the jobs an ad hoc group names, in the caller's write transaction.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::runs::constants::FULL_REFRESH_SETTING;
use crate::runs::models::{RunCommand, RunKind, RunOrigin, RunRequest};
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

/// Each member of group run `request` that builds a node, frozen from its job in the pinned snapshot; an ad hoc group's members build the nodes it froze for them, with its command's settings over each job's own.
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
    let adhoc = request.adhoc_group.as_ref();
    let selection_matches = if let Some(adhoc) = adhoc {
        adhoc
            .selections
            .values()
            .flatten()
            .cloned()
            .collect::<BTreeSet<String>>()
            == request.selection
    } else if request.origin == RunOrigin::Rerun || request.narrowing.is_some() {
        request.selection.is_subset(&group.job.selection)
    } else {
        group.job.selection == request.selection
    };
    if !selection_matches || !request.write_set.is_empty() {
        return Err(ControlError::Invalid(
            "group scope differs from its pinned membership".into(),
        ));
    }
    let mut transaction = transaction;
    let mut children: Vec<RunRequest> = Vec::new();
    for name in group.jobs.keys() {
        let job = definitions.jobs.get(name).ok_or_else(|| {
            ControlError::Invalid(format!("job {name} is absent from the pinned snapshot"))
        })?;
        let selection: BTreeSet<_> = match adhoc {
            Some(adhoc) => adhoc.selections.get(name).cloned().unwrap_or_default(),
            None => job
                .selection
                .intersection(&request.selection)
                .cloned()
                .collect(),
        };
        if selection.is_empty() {
            continue;
        }
        let mut settings = job.settings.clone();
        if adhoc.is_some() {
            settings.extend(request.settings.clone());
        } else if let Some(full_refresh) = request.settings.get(FULL_REFRESH_SETTING) {
            settings.insert(FULL_REFRESH_SETTING.into(), full_refresh.clone());
        }
        let write_set;
        (transaction, write_set) =
            job_write_set(transaction, request.snapshot_id, (&selection, &settings)).await?;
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
            narrowing: match adhoc {
                Some(adhoc) => adhoc.narrowings.get(name).cloned(),
                None => request.narrowing.clone(),
            },
            adhoc_group: None,
            jobs: Default::default(),
            job_settings: Default::default(),
            ..request.clone()
        });
    }
    Ok((transaction, children))
}
