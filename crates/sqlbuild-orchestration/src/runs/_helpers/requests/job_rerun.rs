//! A build within one job run, as a run's page starts a rerun, stays a run of that job; a group filtered by one past run of the group is a rerun of it.

use serde_json::from_value;
use uuid::Uuid;

use crate::runs::_helpers::lifecycle::pinned_jobs::narrow_pinned_jobs;
use crate::runs::models::RunRequest;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::{RunKind, RunOrigin};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// `frozen`, a build within the run `source_run_id` alone that pins no job of its own, as a run of that run's job when it was one with the same command: its job, settings, pinned jobs narrowed to its nodes, job concurrency limits, narrowing and window, as the rerun API keeps them, linked to the run and to the first run of its chain. `None` for any other run, whose rerun stays ad hoc.
pub(crate) async fn keep_source_job(
    transaction: ControlTransaction,
    source_run_id: Uuid,
    frozen: RunRequest,
) -> Result<(ControlTransaction, Option<RunRequest>), ControlError> {
    if !frozen.jobs.is_empty() || !frozen.job_settings.is_empty() {
        return Ok((transaction, None));
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(source_run_id)],
    )
    .await?;
    let Some(row) = rows.first() else {
        return Ok((transaction, None));
    };
    let source: RunRequest = from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    if source.kind != RunKind::Job || source.job_key.is_none() || source.command != frozen.command {
        return Ok((transaction, None));
    }
    let chain_run_id = Some(source.chain_run_id.unwrap_or(source_run_id));
    let mut kept = RunRequest {
        kind: source.kind,
        job_key: source.job_key,
        settings: source.settings,
        jobs: source.jobs,
        job_settings: source.job_settings,
        job_concurrency_limits: source.job_concurrency_limits,
        narrowing: source.narrowing,
        window: source.window,
        rerun_of_run_id: Some(source_run_id),
        chain_run_id,
        ..frozen
    };
    narrow_pinned_jobs(&mut kept);
    Ok((transaction, Some(kept)))
}

/// `frozen`, a run of a group whose filter names one past run, `source_run_id`, linked to that run as its rerun and to the first run of its chain when it was an ended run of the same group whose nodes hold all of `frozen`'s; unchanged otherwise, a run of a job included, so it waits for the group's other runs as any run does.
pub(crate) async fn link_group_rerun(
    transaction: ControlTransaction,
    source_run_id: Option<Uuid>,
    frozen: RunRequest,
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let Some(source_run_id) = source_run_id.filter(|_| frozen.kind == RunKind::JobGroup) else {
        return Ok((transaction, frozen));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json, status FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(source_run_id)],
    )
    .await?;
    let Some(row) = rows.first() else {
        return Ok((transaction, frozen));
    };
    let source: RunRequest = from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let status: RunStatus = from_value(row["status"].clone())
        .map_err(|error| ControlError::Invalid(format!("stored run status: {error}")))?;
    if source.kind != RunKind::JobGroup
        || source.job_key != frozen.job_key
        || !status.is_terminal()
        || !frozen.selection.is_subset(&source.selection)
    {
        return Ok((transaction, frozen));
    }
    Ok((
        transaction,
        RunRequest {
            origin: RunOrigin::Rerun,
            rerun_of_run_id: Some(source_run_id),
            chain_run_id: Some(source.chain_run_id.unwrap_or(source_run_id)),
            ..frozen
        },
    ))
}
