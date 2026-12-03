//! The lease a claim takes: a session keeps its own unexpired claim, and anything else gets a fresh claim sized by its kind.

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::platform::constants::{PLAN_LEASE_SECONDS, REPUBLISH_LEASE_SECONDS, WORK_LEASE_SECONDS};
use crate::platform::models::{LocationWork, StoredLocationWork};
use crate::store::errors::ControlError;

/// The claim id and lease expiry `session_id` holds on `stored` once it claims it at `now`.
pub(crate) fn claim_lease(
    stored: &StoredLocationWork,
    session_id: Uuid,
    now: DateTime<Utc>,
) -> Result<(Uuid, DateTime<Utc>), ControlError> {
    let lease = match &stored.record.request_json.work {
        LocationWork::Plan { .. } => PLAN_LEASE_SECONDS,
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
            stored.claim_id.ok_or(ControlError::Fenced)?,
            stored.claimed_until.ok_or(ControlError::Fenced)?,
        ))
    } else {
        Ok((
            Uuid::now_v7(),
            (now + Duration::seconds(lease)).min(stored.record.expires_at),
        ))
    }
}
