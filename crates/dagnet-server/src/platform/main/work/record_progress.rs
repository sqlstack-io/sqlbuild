//! Fence a stale report before it can extend a claim's progress window.
use crate::api::main::machine::require_instance::require_instance;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::StoredLocationWork;
use crate::platform::types::WorkRecord;
use crate::platform::{constants::MAX_PROGRESS_STEP_CHARS, models::LocationWorkProgress};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::{
    errors::ControlError,
    main::{commit::commit, query::query},
    models::{ControlStore, Parameter, TransactionMode},
};
use uuid::Uuid;
pub async fn record_progress<R: WorkRecord + Sync>(
    store: &ControlStore,
    (location_id, request_id): (Uuid, Uuid),
    progress: &LocationWorkProgress,
) -> Result<bool, ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, stored) =
        read_location_work::<StoredLocationWork<R>>(transaction, request_id).await?;
    let stored = stored
        .filter(|stored| stored.record.location_id() == location_id)
        .ok_or_else(|| ControlError::Invalid("work is not assigned to this location".into()))?;
    let target = stored.record.progress_target()?;
    let transaction =
        require_instance(transaction, (location_id, progress.session_id, target)).await?;
    if let Some(previous) = stored.record.completed_claim() {
        if previous.is_nil() {
            return Err(ControlError::Fenced(None));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let transaction = stored
        .require_claim(transaction, (progress.claim_id, progress.session_id))
        .await?;
    let now = transaction.now;
    let step: String = progress
        .step
        .chars()
        .take(MAX_PROGRESS_STEP_CHARS)
        .collect();
    let (transaction, _) = query(
        transaction,
        "UPDATE {prefix}location_work SET last_progress_at=$3, progress_step=$4 \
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
