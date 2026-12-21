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
use dagnet_store::store::models::ControlTransaction;

impl dagnet_server::platform::types::WorkRecord for LocationWorkRecord {
    const KINDS: &'static [&'static str] = LOCATION_WORK_KINDS;
    fn expires_at(&self) -> chrono::DateTime<chrono::Utc> {
        self.expires_at
    }
    fn location_id(&self) -> Uuid {
        self.request_json.location_id
    }
    fn progress_target(&self) -> Result<&str, ControlError> {
        if !matches!(
            self.request_json.work,
            LocationWork::Plan { .. } | LocationWork::Republish { .. }
        ) {
            return Err(ControlError::Invalid(
                "only plans and republishes report progress".into(),
            ));
        }
        Ok(&self.request_json.target)
    }
    fn completed_claim(&self) -> Option<Uuid> {
        self.result_json.as_ref().map(|previous| previous.claim_id)
    }
    async fn close_stalled(
        transaction: ControlTransaction,
        stored: &StoredLocationWork,
    ) -> Result<ControlTransaction, ControlError> {
        let result = (
            stored.record.request_json.request_id,
            stalled_result(stored),
        );
        finish_work_with_errors(transaction, vec![result]).await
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
