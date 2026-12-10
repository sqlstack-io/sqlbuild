//! A build within one job run, as a run's page starts a rerun, stays a run of that job.

use serde_json::from_value;
use uuid::Uuid;

use crate::runs::models::{RunKind, RunRequest};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Make `frozen`, a build within the run `source_run_id` alone, a run of that run's job when it was one: its job, settings, pools, narrowing and window, as the rerun API keeps them, linked to the run and to the first run of its chain. A group's run or an ad-hoc run leaves `frozen` ad hoc; whether it changed is returned.
pub(crate) async fn keep_source_job(
    transaction: ControlTransaction,
    source_run_id: Uuid,
    frozen: &mut RunRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(source_run_id)],
    )
    .await?;
    let Some(row) = rows.first() else {
        return Ok((transaction, false));
    };
    let source: RunRequest = from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    if source.kind != RunKind::Job || source.job_key.is_none() {
        return Ok((transaction, false));
    }
    frozen.kind = source.kind;
    frozen.job_key = source.job_key;
    frozen.settings = source.settings;
    frozen.job_settings = source.job_settings;
    frozen.pools = source.pools;
    frozen.narrowing = source.narrowing;
    frozen.window = source.window;
    frozen.rerun_of_run_id = Some(source_run_id);
    frozen.chain_run_id = Some(source.chain_run_id.unwrap_or(source_run_id));
    Ok((transaction, true))
}
