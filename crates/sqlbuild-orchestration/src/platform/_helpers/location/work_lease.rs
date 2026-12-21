//! An overdue claim is closed before its stale result can be accepted.

use crate::platform::constants::LOCATION_WORK_KINDS;
use crate::platform::constants::{PLAN_LEASE_SECONDS, REPUBLISH_LEASE_SECONDS, WORK_LEASE_SECONDS};
use crate::platform::main::work::fail_stalled_work::fail_stalled_work;
use crate::platform::models::{LocationWork, LocationWorkRecord};
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::stalled_result;
use crate::platform::_helpers::plans::plan_errors::finish_work_with_errors;
use crate::platform::types::StoredLocationWork;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlTransaction;

/// A later writer hold can excuse temporary silence, but cannot revive a claim already rejected for stalling.
pub(crate) async fn require_claim(
    transaction: ControlTransaction,
    stored: &StoredLocationWork,
    (claim_id, session_id): (Uuid, Uuid),
) -> Result<ControlTransaction, ControlError> {
    stored.require_lease(claim_id, session_id, transaction.now)?;
    if stored.stalled == 1 {
        let result = (
            stored.record.request_json.request_id,
            stalled_result(stored),
        );
        commit(finish_work_with_errors(transaction, vec![result]).await?).await?;
        return Err(ControlError::Fenced(None));
    }
    Ok(transaction)
}
impl dagnet_server::platform::types::WorkRecord for LocationWorkRecord {
    const KINDS: &'static [&'static str] = LOCATION_WORK_KINDS;
    fn expires_at(&self) -> chrono::DateTime<chrono::Utc> {
        self.expires_at
    }
    fn lease_seconds(&self) -> i64 {
        match &self.request_json.work {
            LocationWork::Plan { .. } | LocationWork::Preview { .. } => PLAN_LEASE_SECONDS,
            LocationWork::Republish { .. } => REPUBLISH_LEASE_SECONDS,
            LocationWork::EvaluateSensor { evaluation } => {
                (2 * i64::from(evaluation.definition.timeout_seconds.get())).max(WORK_LEASE_SECONDS)
            }
            _ => WORK_LEASE_SECONDS,
        }
    }
    async fn fail_stalled(
        transaction: ControlTransaction,
        scope: (Uuid, &str),
    ) -> Result<ControlTransaction, ControlError> {
        Ok(fail_stalled_work(transaction, Some(scope)).await?.0)
    }
}
