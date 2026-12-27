//! Read one request as a person reads it: only when it belongs to the location and target they named, failed once it stalled, and a waiting plan with how many plans wait ahead of it.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::stalled_result;
use crate::platform::models::{LocationWork, LocationWorkRecord};
use crate::platform::types::StoredLocationWork;
use dagnet_server::platform::main::work::plans_ahead::plans_ahead;
use dagnet_server::platform::main::work::read_location_work::read_location_work;
use dagnet_server::platform::models::WorkProgress;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(in crate::platform) async fn read_target_work(
    transaction: ControlTransaction,
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<(ControlTransaction, Option<LocationWorkRecord>, bool), ControlError> {
    let now: DateTime<Utc> = transaction.now;
    let (transaction, stored) =
        read_location_work::<StoredLocationWork>(transaction, request_id).await?;
    let Some(stored) = stored.filter(|stored| {
        stored.record.request_json.location_id == location_id
            && stored.record.request_json.target == target
    }) else {
        return Ok((transaction, None, false));
    };
    let queued: bool = stored.claim_id.is_none()
        && stored.record.completed_at.is_none()
        && matches!(stored.record.request_json.work, LocationWork::Plan { .. });
    let (transaction, ahead) = if queued {
        plans_ahead(
            transaction,
            (location_id, target, request_id),
            stored.record.requested_at,
        )
        .await?
    } else {
        (transaction, 0)
    };
    let stalled = stored.stalled == 1 && stored.record.result_json.is_none();
    Ok((transaction, Some(as_read(stored, (now, ahead))), stalled))
}

/// `stored` with the result it stalled into, or, while it waits, its progress, with `ahead` plans waiting before it while no location has taken it.
fn as_read(stored: StoredLocationWork, (now, ahead): (DateTime<Utc>, i64)) -> LocationWorkRecord {
    let stalled = (stored.stalled == 1 && stored.record.result_json.is_none())
        .then(|| stalled_result(&stored));
    let step = stored.step(ahead);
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
