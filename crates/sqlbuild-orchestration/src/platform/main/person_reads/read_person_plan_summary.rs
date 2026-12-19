//! A plan request's state with its summary, which the plan page polls instead of the whole document.

use serde_json::Value;
use uuid::Uuid;

use crate::plan_reads::models::{PlanSummaryRead, PlanTimings};
use crate::platform::_helpers::plans::plan_members::planned_summary;
use crate::platform::constants::PLAN_TIMINGS_KEY;
use crate::platform::main::person_reads::read_person_plan::read_person_plan;
use crate::platform::models::{LocationWork, LocationWorkOutcome, PlanMember};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The requester's plan as `read_person_plan` authorizes it, with a plan document as its summary.
pub async fn read_person_plan_summary(
    store: &ControlStore,
    reader: (&AuditContext, Uuid),
    plan: (Uuid, &str, Uuid),
) -> Result<Option<PlanSummaryRead>, ControlError> {
    let Some(record) = read_person_plan(store, reader, plan).await? else {
        return Ok(None);
    };
    let timings: Option<PlanTimings> = match &record.result_json {
        Some(result) => match &result.outcome {
            LocationWorkOutcome::Plan { document, .. } => plan_timings(document)?,
            _ => None,
        },
        None => None,
    };
    let members: Vec<PlanMember> = match &record.request_json.work {
        LocationWork::Plan { members, .. } => members.clone(),
        _ => Vec::new(),
    };
    let progress = record.progress;
    let answered_seconds: Option<f64> = record
        .completed_at
        .map(|completed| (completed - record.requested_at).num_milliseconds() as f64 / 1000.0);
    let outcome: Option<LocationWorkOutcome> =
        record.result_json.map(|result| match result.outcome {
            LocationWorkOutcome::Plan { document, diffs } => LocationWorkOutcome::Plan {
                document: planned_summary(&document, &members),
                diffs,
            },
            outcome => outcome,
        });
    Ok(Some(PlanSummaryRead {
        expires_at: record.expires_at,
        outcome,
        timings,
        progress,
        answered_seconds,
    }))
}

/// The document's planning timings; a failed plan's report has none.
fn plan_timings(document: &Value) -> Result<Option<PlanTimings>, ControlError> {
    let Some(timings) = document.get(PLAN_TIMINGS_KEY) else {
        return Ok(None);
    };
    serde_json::from_value(timings.clone())
        .map(Some)
        .map_err(|error| ControlError::Invalid(format!("plan timings: {error}")))
}
