//! The lease a claim takes, where a session keeps its own unexpired claim and anything else gets a fresh claim sized by its kind, and whether a result still holds it.

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::stalled_result;
use crate::platform::_helpers::plans::plan_errors::finish_work_with_errors;
use crate::platform::constants::{PLAN_LEASE_SECONDS, REPUBLISH_LEASE_SECONDS, WORK_LEASE_SECONDS};
use crate::platform::models::{LocationWork, StoredLocationWork};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlTransaction;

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

/// A later writer hold can excuse temporary silence, but cannot revive a claim already rejected for stalling.
pub(crate) async fn require_claim(
    transaction: ControlTransaction,
    stored: &StoredLocationWork,
    (claim_id, session_id): (Uuid, Uuid),
) -> Result<ControlTransaction, ControlError> {
    if stored.claim_id != Some(claim_id)
        || stored.session_id != Some(session_id)
        || stored
            .claimed_until
            .is_none_or(|until| until <= transaction.now)
        || stored.record.expires_at <= transaction.now
    {
        return Err(ControlError::Fenced(None));
    }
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
