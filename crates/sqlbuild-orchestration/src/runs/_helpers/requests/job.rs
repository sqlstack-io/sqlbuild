//! Freeze execution inputs from one published job or group in the caller's write transaction.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::runs::constants::FULL_REFRESH_SETTING;
use crate::runs::models::{JobRunRequest, RunCommand, RunKind, RunOrigin, RunRequest};
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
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
    let selection_matches = if request.origin == RunOrigin::Rerun {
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
            ..request.clone()
        });
    }
    Ok((transaction, children))
}

/// Why a run of a job group that narrows it is refused, naming the command that runs the one job it picks whole; the Plan page shows the same words.
pub(crate) fn narrowed_group_refusal(request: &JobRunRequest) -> String {
    let picked: Option<&str> = match (request.select.as_slice(), request.exclude.is_empty()) {
        ([only], true) => only
            .strip_prefix("job:")
            .filter(|job| !job.is_empty() && !job.contains([',', '+', '*', '?', ' '])),
        _ => None,
    };
    match picked {
        Some(job) => format!(
            "a job group cannot be narrowed; to run job {job} on its own, run sqb build --select job:{job}"
        ),
        None => {
            "a job group cannot be narrowed; run the whole group, or narrow one of its jobs".into()
        }
    }
}
