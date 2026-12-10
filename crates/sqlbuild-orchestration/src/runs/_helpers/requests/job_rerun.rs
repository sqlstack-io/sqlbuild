//! A build within one job run, as a run's page starts a rerun, stays a run of that job.

use serde_json::from_value;
use uuid::Uuid;

use crate::runs::models::{RunKind, RunRequest};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// `frozen`, a build within the run `source_run_id` alone that pins no job of its own, as a run of that run's job when it was one with the same command: its job, settings, pools, narrowing and window, as the rerun API keeps them, linked to the run and to the first run of its chain. `None` for any other run, whose rerun stays ad hoc.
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
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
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
    Ok((
        transaction,
        Some(RunRequest {
            kind: source.kind,
            job_key: source.job_key,
            settings: source.settings,
            job_settings: source.job_settings,
            pools: source.pools,
            narrowing: source.narrowing,
            window: source.window,
            rerun_of_run_id: Some(source_run_id),
            chain_run_id,
            ..frozen
        }),
    ))
}
