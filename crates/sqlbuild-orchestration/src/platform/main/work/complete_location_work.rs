//! A completion is immutable; only the current unexpired claim may publish its result, redacted.

use crate::platform::models::LocationWorkRecord;
use sqlbuild_core::redaction::main::redact_error_text::redact_error_text;
use uuid::Uuid;

use crate::plan_reads::main::valid_plan_diffs::valid_plan_diffs;
use crate::platform::_helpers::plans::plan_diffs::split_plan_diffs;
use crate::platform::_helpers::plans::plan_members::redacted_plan;
use crate::platform::constants::MAX_PUBLISH_ERROR_CHARS;

use crate::platform::models::{LocationWorkOutcome, LocationWorkResult};
use dagnet_server::sensors::models::SensorFunctionOutcome;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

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
    dagnet_server::platform::main::work::complete_location_work::complete_location_work::<
        LocationWorkRecord,
    >(store, (location_id, request_id), (result, &diffs))
    .await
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
