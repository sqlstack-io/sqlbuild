//! Read one request as a person reads it: only when it belongs to the location and target they named, failed once it stalled.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::stalled_result;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{LocationWorkRecord, StoredLocationWork, WorkProgress};
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

/// The step unclaimed work reports.
const UNCLAIMED_STEP: &str = "Waiting for the location to take it";

pub(in crate::platform) async fn read_target_work(
    transaction: ControlTransaction,
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<(ControlTransaction, Option<LocationWorkRecord>), ControlError> {
    let now: DateTime<Utc> = transaction.now;
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
    let record = stored
        .filter(|stored| {
            stored.record.request_json.location_id == location_id
                && stored.record.request_json.target == target
        })
        .map(|stored| as_read(stored, now));
    Ok((transaction, record))
}

/// `stored` with the result it stalled into, or, while it waits, its progress.
fn as_read(stored: StoredLocationWork, now: DateTime<Utc>) -> LocationWorkRecord {
    let stalled = (stored.stalled == 1 && stored.record.result_json.is_none())
        .then(|| stalled_result(&stored));
    let step: Option<String> = match (&stored.progress_step, stored.claim_id) {
        (Some(step), _) => Some(step.clone()),
        (None, None) => Some(UNCLAIMED_STEP.to_owned()),
        (None, Some(_)) => None,
    };
    let mut record: LocationWorkRecord = stored.record;
    if let Some(result) = stalled {
        record.result_json = Some(result);
        record.completed_at = Some(now);
    }
    if record.result_json.is_none() && record.expires_at > now {
        record.progress = Some(WorkProgress {
            step,
            elapsed_seconds: (now - record.requested_at).num_seconds(),
        });
    }
    record
}
