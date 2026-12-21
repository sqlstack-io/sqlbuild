use crate::platform::models::StoredLocationWork;
use crate::platform::types::WorkRecord;
use chrono::{DateTime, Duration, Utc};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;

/// The claim id and lease expiry `session_id` holds on `stored` once it claims it at `now`.
pub(crate) fn claim_lease<R: WorkRecord>(
    stored: &StoredLocationWork<R>,
    session_id: Uuid,
    now: DateTime<Utc>,
) -> Result<(Uuid, DateTime<Utc>), ControlError> {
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
            (now + Duration::seconds(stored.record.lease_seconds()))
                .min(stored.record.expires_at()),
        ))
    }
}
impl<R: WorkRecord> StoredLocationWork<R> {
    /// A later writer hold can excuse temporary silence, but cannot revive a claim already rejected for stalling.
    pub async fn require_claim(
        &self,
        transaction: ControlTransaction,
        (claim_id, session_id): (Uuid, Uuid),
    ) -> Result<ControlTransaction, ControlError> {
        self.require_lease(claim_id, session_id, transaction.now)?;
        if self.stalled == 1 {
            dagnet_store::store::main::commit::commit(R::close_stalled(transaction, self).await?)
                .await?;
            return Err(ControlError::Fenced(None));
        }
        Ok(transaction)
    }
    fn require_lease(
        &self,
        claim_id: Uuid,
        session_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), ControlError> {
        if self.claim_id != Some(claim_id)
            || self.session_id != Some(session_id)
            || self.claimed_until.is_none_or(|until| until <= now)
            || self.record.expires_at() <= now
        {
            return Err(ControlError::Fenced(None));
        }
        Ok(())
    }
}
/// The step a plan no location has taken shows: how many plans wait ahead of it, when any do.
fn unclaimed_step(ahead: i64) -> String {
    match ahead {
        0 => crate::platform::constants::UNCLAIMED_STEP.to_owned(),
        1 => "Waiting for 1 plan ahead of yours".to_owned(),
        _ => format!("Waiting for {ahead} plans ahead of yours"),
    }
}
impl<R> StoredLocationWork<R> {
    pub fn step(&self, ahead: i64) -> Option<String> {
        match (&self.progress_step, self.claim_id) {
            (Some(step), _) => Some(step.clone()),
            (None, None) => Some(unclaimed_step(ahead)),
            (None, Some(_)) => None,
        }
    }
}
