//! Record a bounded step after the host has authorized the work and checked its lease.
use crate::platform::{constants::MAX_PROGRESS_STEP_CHARS, models::LocationWorkProgress};
use dagnet_store::store::{
    errors::ControlError,
    main::{commit::commit, query::query},
    models::{ControlTransaction, Parameter},
};
use uuid::Uuid;
pub async fn record_progress(
    transaction: ControlTransaction,
    request_id: Uuid,
    progress: &LocationWorkProgress,
) -> Result<bool, ControlError> {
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
