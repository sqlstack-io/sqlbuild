use crate::platform::_helpers::location::republish_status::published_here;
use crate::platform::_helpers::plans::plan_diffs::store_plan_diffs;
use crate::platform::_helpers::plans::plan_members::plan_shaped;
use crate::platform::constants::PLAN_DOCUMENT_BYTES;
use crate::platform::models::{
    LocationWork, LocationWorkOutcome, LocationWorkRecord, LocationWorkResult,
};
use crate::sensors::constants::MAX_SENSOR_RUN_REQUESTS;
use dagnet_server::sensors::models::SensorFunctionOutcome;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;
impl dagnet_server::platform::types::WorkCompletion for LocationWorkRecord {
    type Outcome = LocationWorkResult;
    type Attachments = std::collections::BTreeMap<String, crate::plan_reads::models::PlanModelDiff>;
    fn target(&self) -> &str {
        &self.request_json.target
    }
    fn previous(&self) -> Option<&Self::Outcome> {
        self.result_json.as_ref()
    }
    fn claim(result: &Self::Outcome) -> (Uuid, Uuid) {
        (result.claim_id, result.session_id)
    }
    async fn accepts(
        &self,
        transaction: ControlTransaction,
        result: &Self::Outcome,
    ) -> Result<(ControlTransaction, bool), ControlError> {
        let (transaction, published) =
            published_here(transaction, &self.request_json, &result.outcome).await?;
        let valid = published && valid_outcome(&self.request_json.work, &result.outcome);
        Ok((transaction, valid))
    }
    async fn store_attachments(
        transaction: ControlTransaction,
        request_id: Uuid,
        attachments: &Self::Attachments,
    ) -> Result<ControlTransaction, ControlError> {
        store_plan_diffs(transaction, request_id, attachments).await
    }
}

/// Whether the outcome answers the work it claims to, within the bounds the server accepts.
fn valid_outcome(work: &LocationWork, outcome: &LocationWorkOutcome) -> bool {
    match (work, outcome) {
        (_, LocationWorkOutcome::Superseded {})
        | (LocationWork::CheckConnection {}, LocationWorkOutcome::Connection { .. })
        | (LocationWork::SyncWarehouse {}, LocationWorkOutcome::SyncStarted {})
        | (LocationWork::Republish { .. }, LocationWorkOutcome::Published { .. }) => true,
        (LocationWork::Republish { .. }, LocationWorkOutcome::PublishFailed { error, .. }) => {
            !error.trim().is_empty()
        }
        (
            LocationWork::Plan {
                members, previews, ..
            },
            LocationWorkOutcome::Plan { document, .. },
        ) => {
            plan_shaped(document, members, *previews)
                && serde_json::to_vec(document)
                    .is_ok_and(|bytes| bytes.len() <= PLAN_DOCUMENT_BYTES)
        }
        (LocationWork::Preview { .. }, LocationWorkOutcome::Preview { document }) => {
            document.is_object()
                && serde_json::to_vec(document)
                    .is_ok_and(|bytes| bytes.len() <= PLAN_DOCUMENT_BYTES)
        }
        (
            LocationWork::EvaluateSensor { .. },
            LocationWorkOutcome::SensorEvaluation { outcome },
        ) => match outcome {
            SensorFunctionOutcome::Requested { runs, .. } => {
                runs.len() <= MAX_SENSOR_RUN_REQUESTS
                    && runs
                        .iter()
                        .all(|run| !run.run_key.trim().is_empty() && !run.job.trim().is_empty())
            }
            SensorFunctionOutcome::Skipped { reason, .. } => !reason.trim().is_empty(),
            SensorFunctionOutcome::Handled { .. }
            | SensorFunctionOutcome::Failed { .. }
            | SensorFunctionOutcome::TimedOut => true,
        },
        _ => false,
    }
}
