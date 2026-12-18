//! A location's progress on a claimed plan or republish keeps it from stalling; only the current unexpired claim may report it.

use uuid::Uuid;

use crate::platform::constants::MAX_PROGRESS_STEP_CHARS;
use crate::platform::main::installation::require_instance::require_instance;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{LocationWork, LocationWorkProgress};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Record `progress` on the work; false when it already finished, `Fenced` once the claim ended or the work stalled.
pub async fn report_work_progress(
    store: &ControlStore,
    (location_id, request_id): (Uuid, Uuid),
    progress: &LocationWorkProgress,
) -> Result<bool, ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
    let stored = stored
        .filter(|stored| stored.record.request_json.location_id == location_id)
        .ok_or_else(|| ControlError::Invalid("work is not assigned to this location".into()))?;
    if !matches!(
        stored.record.request_json.work,
        LocationWork::Plan { .. } | LocationWork::Republish { .. }
    ) {
        return Err(ControlError::Invalid(
            "only plans and republishes report progress".into(),
        ));
    }
    let transaction = require_instance(
        transaction,
        (
            location_id,
            progress.session_id,
            &stored.record.request_json.target,
        ),
    )
    .await?;
    if let Some(previous) = &stored.record.result_json {
        if previous.claim_id.is_nil() {
            return Err(ControlError::Fenced(None));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let now = transaction.now;
    if stored.claim_id != Some(progress.claim_id)
        || stored.session_id != Some(progress.session_id)
        || stored.claimed_until.is_none_or(|until| until <= now)
        || stored.record.expires_at <= now
        || stored.stalled == 1
    {
        return Err(ControlError::Fenced(None));
    }
    let step: String = progress
        .step
        .chars()
        .take(MAX_PROGRESS_STEP_CHARS)
        .collect();
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_location_work SET last_progress_at=$3, progress_step=$4 \
         WHERE request_id=$1 AND claim_id=$2 AND completed_at IS NULL",
        vec![
            Parameter::Id(request_id),
            Parameter::Id(progress.claim_id),
            Parameter::Time(now),
            Parameter::Text(step),
        ],
    )
    .await?;
    commit(transaction).await?;
    Ok(true)
}
