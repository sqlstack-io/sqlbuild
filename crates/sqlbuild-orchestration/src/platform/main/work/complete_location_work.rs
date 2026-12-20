//! A completion is immutable; only the current unexpired claim may publish its result, redacted.

use serde_json::json;
use sqlbuild_core::redaction::main::redact_error_text::redact_error_text;
use uuid::Uuid;

use crate::plan_reads::main::valid_plan_diffs::valid_plan_diffs;
use crate::platform::_helpers::location::republish_status::published_here;
use crate::platform::_helpers::location::work_lease::require_claim;
use crate::platform::_helpers::plans::plan_diffs::{split_plan_diffs, store_plan_diffs};
use crate::platform::_helpers::plans::plan_members::{plan_shaped, redacted_plan};
use crate::platform::constants::{MAX_PUBLISH_ERROR_CHARS, PLAN_DOCUMENT_BYTES};
use crate::platform::main::installation::require_instance::require_instance;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{LocationWork, LocationWorkOutcome, LocationWorkResult};
use crate::sensors::constants::MAX_SENSOR_RUN_REQUESTS;
use crate::sensors::models::SensorFunctionOutcome;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

pub async fn complete_location_work(
    store: &ControlStore,
    (location_id, request_id): (Uuid, Uuid),
    result: &LocationWorkResult,
) -> Result<bool, ControlError> {
    let (result, diffs) = split_plan_diffs(redacted(result));
    let result = &result;
    if !valid_plan_diffs(&diffs) {
        return Err(ControlError::Invalid(
            "plan diffs exceed the stored bounds".into(),
        ));
    }
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
    let stored = stored
        .filter(|stored| stored.record.request_json.location_id == location_id)
        .ok_or_else(|| ControlError::Invalid("work is not assigned to this location".into()))?;
    let transaction = require_instance(
        transaction,
        (
            location_id,
            result.session_id,
            &stored.record.request_json.target,
        ),
    )
    .await?;
    if let Some(previous) = stored.record.result_json {
        if previous.claim_id.is_nil() && previous != *result {
            return Err(ControlError::Fenced(None));
        }
        if previous != *result {
            return Err(ControlError::Invalid(
                "location work already has a different result".into(),
            ));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let transaction =
        require_claim(transaction, &stored, (result.claim_id, result.session_id)).await?;
    let (transaction, published) =
        published_here(transaction, &stored.record.request_json, &result.outcome).await?;
    let valid = published && valid_outcome(&stored.record.request_json.work, &result.outcome);
    if !valid {
        return Err(ControlError::Invalid(
            "location result does not match its work".into(),
        ));
    }
    let now = transaction.now;
    let (transaction, _) = query(transaction,
        "UPDATE sqb_location_work SET result_json=$2, completed_at=$3 WHERE request_id=$1 AND completed_at IS NULL",
        vec![Parameter::Id(request_id), Parameter::Json(json!(result)), Parameter::Time(now)]).await?;
    let transaction = store_plan_diffs(transaction, request_id, &diffs).await?;
    commit(transaction).await?;
    Ok(true)
}

/// A preview's SQL is dropped, since its reader may lack `view.sql`; warehouse text in a plan's or preview's error and warnings, a sensor's traceback and a publish error is redacted before it is compared or stored.
fn redacted(result: &LocationWorkResult) -> LocationWorkResult {
    let mut result = result.clone();
    if let LocationWorkOutcome::PublishFailed { error, .. } = &mut result.outcome {
        *error = redact_error_text(error)
            .chars()
            .take(MAX_PUBLISH_ERROR_CHARS)
            .collect();
    }
    if let LocationWorkOutcome::SensorEvaluation {
        outcome: SensorFunctionOutcome::Failed { error },
    } = &mut result.outcome
    {
        *error = redact_error_text(error);
    }
    if let LocationWorkOutcome::Plan { document, .. } = &mut result.outcome {
        *document = redacted_plan(std::mem::take(document));
    }
    if let LocationWorkOutcome::Preview { document } = &mut result.outcome {
        if let Some(fields) = document.as_object_mut() {
            fields.remove("sql");
        }
        for pointer in ["/error/message", "/error/help"] {
            if let Some(serde_json::Value::String(text)) = document.pointer_mut(pointer) {
                *text = redact_error_text(text);
            }
        }
    }
    result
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
