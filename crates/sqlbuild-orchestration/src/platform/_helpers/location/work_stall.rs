//! Plans and republishes whose location stopped reporting fail instead of waiting out their deadline, decided on the database clock.

use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::platform::_helpers::plans::plan_errors::plan_error_result;
use crate::platform::constants::{
    LOCATION_SILENCE_SECONDS, LOCATION_SILENT_CODE, PLAN_PROGRESS_SILENCE_SECONDS,
    REPUBLISH_PROGRESS_SILENCE_SECONDS,
};
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{
    LocationWork, LocationWorkOutcome, LocationWorkResult, StoredLocationWork,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// One stalled row `fail_stalled_work` finishes.
#[derive(Deserialize)]
pub(crate) struct StalledRow {
    pub(crate) request_id: Uuid,
    #[serde(flatten)]
    pub(crate) work: StoredLocationWork,
}

/// The result stalled `work` finishes with: a plan error report or a failed republish.
pub(crate) fn stalled_result(work: &StoredLocationWork) -> LocationWorkResult {
    let republish: bool = matches!(
        work.record.request_json.work,
        LocationWork::Republish { .. }
    );
    let (noun, again) = if republish {
        ("republish", "republish again")
    } else {
        ("plan", "plan again")
    };
    let message: String = if work.last_progress_at.is_some() {
        let limit: i64 = if republish {
            REPUBLISH_PROGRESS_SILENCE_SECONDS
        } else {
            PLAN_PROGRESS_SILENCE_SECONDS
        };
        let step: String = work
            .progress_step
            .as_deref()
            .map(|step| format!(" (last step: {step})"))
            .unwrap_or_default();
        format!(
            "The location stopped reporting progress on this {noun} for over {limit} seconds{step}; {again}."
        )
    } else if work.claim_id.is_some() {
        format!(
            "The location that took this {noun} has not checked in for over \
             {LOCATION_SILENCE_SECONDS} seconds; {again}."
        )
    } else {
        format!(
            "No sqb location serve has checked in for over {LOCATION_SILENCE_SECONDS} seconds, \
             so nothing took this {noun}; start it and {again}."
        )
    };
    let session_id: Uuid = work.session_id.unwrap_or_else(Uuid::nil);
    if !republish {
        return plan_error_result(
            session_id,
            json!({"code": LOCATION_SILENT_CODE, "message": message}),
        );
    }
    LocationWorkResult {
        claim_id: Uuid::nil(),
        session_id,
        outcome: LocationWorkOutcome::PublishFailed {
            generation: work.record.generation,
            error: message,
        },
    }
}
pub(crate) async fn stalled_rows(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, Vec<StalledRow>), ControlError> {
    dagnet_server::platform::main::stalled_rows::stalled_rows(transaction, scope).await
}
/// Recheck a newly observed stall under the writer before showing a terminal result.
pub(in crate::platform) async fn fence_stall(
    store: &ControlStore,
    scope: (Uuid, &str, Uuid),
) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = transaction.now;
    let (mut transaction, record, stalled) = read_target_work(transaction, scope).await?;
    if stalled && let Some(record) = &record {
        (transaction, _) = query(transaction,
            "UPDATE sqb_location_work SET result_json=$2, completed_at=$3 WHERE request_id=$1 AND completed_at IS NULL",
            vec![Parameter::Id(scope.2), Parameter::Json(serde_json::json!(record.result_json)), Parameter::Time(now)]).await?;
    }
    commit(transaction).await
}
