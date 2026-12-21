//! Serialized leases fence results from replaced location instances and uncertain poll retries; plans and previews go last, a poll takes only the work its scope names and never a plan it names as held, and a plan or republish never moves to another instance.

use uuid::Uuid;

use crate::platform::_helpers::location::work_lease::claim_lease;
use crate::platform::_helpers::location::work_stall::StalledRow;
use crate::platform::constants::LOCATION_WORK_KINDS;
use crate::platform::main::work::fail_stalled_work::fail_stalled_work;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::LocationWorkClaim;
use dagnet_server::api::main::machine::require_instance::require_instance;
use dagnet_server::platform::main::{candidates::candidates, needs_writer::needs_writer};
use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use dagnet_store::store::types::Row;

pub async fn claim_location_work(
    store: &ControlStore,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<Option<LocationWorkClaim>, ControlError> {
    let instance = (location_id, poll.session_id, poll.target.as_str());
    let read = require_instance(begin(store, TransactionMode::Read).await?, instance).await?;
    let (read, needed) =
        needs_writer::<StalledRow>(LOCATION_WORK_KINDS, read, location_id, poll).await?;
    commit(read).await?;
    if !needed {
        return Ok(None);
    }
    let transaction =
        require_instance(begin(store, TransactionMode::Write).await?, instance).await?;
    let (transaction, _) =
        fail_stalled_work(transaction, Some((location_id, &poll.target))).await?;
    let (transaction, rows) =
        candidates(LOCATION_WORK_KINDS, transaction, location_id, poll).await?;
    claim(transaction, poll, &rows).await
}

async fn claim(
    transaction: ControlTransaction,
    poll: &LocationWorkPoll,
    rows: &[Row],
) -> Result<Option<LocationWorkClaim>, ControlError> {
    let now = transaction.now;
    let Some(row) = rows.first() else {
        commit(transaction).await?;
        return Ok(None);
    };
    let request_id = serde_json::from_value(row["request_id"].clone())
        .map_err(|error| ControlError::Invalid(format!("invalid work identity: {error}")))?;
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
    let stored = stored.ok_or_else(|| ControlError::Invalid("location work disappeared".into()))?;
    let (claim_id, lease_expires_at) = claim_lease(&stored, poll.session_id, now)?;
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_location_work SET claim_id=$1, session_id=$2, claimed_until=$3, \
         claimed_at=CASE WHEN claim_id=$1 THEN claimed_at ELSE $5 END, \
         last_progress_at=CASE WHEN claim_id=$1 THEN last_progress_at END, \
         progress_step=CASE WHEN claim_id=$1 THEN progress_step END WHERE request_id=$4",
        vec![
            Parameter::Id(claim_id),
            Parameter::Id(poll.session_id),
            Parameter::Time(lease_expires_at),
            Parameter::Id(request_id),
            Parameter::Time(now),
        ],
    )
    .await?;
    commit(transaction).await?;
    Ok(Some(LocationWorkClaim {
        request: stored.record.request_json,
        generation: stored.record.generation,
        claim_id,
        session_id: poll.session_id,
        lease_expires_at,
    }))
}
