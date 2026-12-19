//! The lease a claim takes, where a session keeps its own unexpired claim and anything else gets a fresh claim sized by its kind, and whether a result still holds it.

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::platform::constants::{PLAN_LEASE_SECONDS, REPUBLISH_LEASE_SECONDS, WORK_LEASE_SECONDS};
use crate::platform::models::{LocationWork, LocationWorkResult, StoredLocationWork};
use dagnet_store::store::errors::ControlError;

/// The claim id and lease expiry `session_id` holds on `stored` once it claims it at `now`.
pub(crate) fn claim_lease(
    stored: &StoredLocationWork,
    session_id: Uuid,
    now: DateTime<Utc>,
) -> Result<(Uuid, DateTime<Utc>), ControlError> {
    let lease = match &stored.record.request_json.work {
        LocationWork::Plan { .. } | LocationWork::Preview { .. } => PLAN_LEASE_SECONDS,
        LocationWork::Republish { .. } => REPUBLISH_LEASE_SECONDS,
        LocationWork::EvaluateSensor { evaluation } => {
            (2 * i64::from(evaluation.definition.timeout_seconds.get())).max(WORK_LEASE_SECONDS)
        }
        _ => WORK_LEASE_SECONDS,
    };
    let retained = stored.session_id == Some(session_id)
        && stored.claimed_until.is_some_and(|until| until > now);
    if retained {
        Ok((
            stored.claim_id.ok_or(ControlError::Fenced(None))?,
            stored.claimed_until.ok_or(ControlError::Fenced(None))?,
        ))
    } else {
        Ok((
            Uuid::now_v7(),
            (now + Duration::seconds(lease)).min(stored.record.expires_at),
        ))
    }
}

/// Whether `result` comes from the claim and session that hold `stored` now, before the claim, the work or the location stalled.
pub(crate) fn holds_claim(
    stored: &StoredLocationWork,
    result: &LocationWorkResult,
    now: DateTime<Utc>,
) -> bool {
    stored.claim_id == Some(result.claim_id)
        && stored.session_id == Some(result.session_id)
        && stored.claimed_until.is_some_and(|until| until > now)
        && stored.record.expires_at > now
        && stored.stalled != 1
}
