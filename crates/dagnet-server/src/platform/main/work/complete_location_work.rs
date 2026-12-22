//! A completion is immutable; only the current unexpired claim may publish its result, redacted.

use serde_json::json;
use uuid::Uuid;

use crate::api::main::machine::require_instance::require_instance;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::StoredLocationWork;
use crate::platform::types::WorkCompletion;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

pub async fn complete_location_work<R: WorkCompletion>(
    store: &ControlStore,
    (location_id, request_id): (Uuid, Uuid),
    (result, attachments): (&R::Outcome, &R::Attachments),
) -> Result<bool, ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, stored) =
        read_location_work::<StoredLocationWork<R>>(transaction, request_id).await?;
    let stored = stored
        .filter(|stored| stored.record.location_id() == location_id)
        .ok_or_else(|| ControlError::Invalid("work is not assigned to this location".into()))?;
    let (claim_id, session_id) = R::claim(result);
    let transaction = require_instance(
        transaction,
        (location_id, session_id, stored.record.target()),
    )
    .await?;
    if let Some(previous) = stored.record.previous() {
        if R::claim(previous).0.is_nil() && previous != result {
            return Err(ControlError::Fenced(None));
        }
        if previous != result {
            return Err(ControlError::Invalid(
                "location work already has a different result".into(),
            ));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let transaction = stored
        .require_claim(transaction, (claim_id, session_id))
        .await?;
    let (transaction, valid) = stored.record.accepts(transaction, result).await?;
    if !valid {
        return Err(ControlError::Invalid(
            "location result does not match its work".into(),
        ));
    }
    let now = transaction.now;
    let (transaction, _) = query(transaction,
        "UPDATE {prefix}location_work SET result_json=$2, completed_at=$3 WHERE request_id=$1 AND completed_at IS NULL",
        vec![Parameter::Id(request_id), Parameter::Json(json!(result)), Parameter::Time(now)]).await?;
    let transaction = R::store_attachments(transaction, request_id, attachments).await?;
    commit(transaction).await?;
    Ok(true)
}
