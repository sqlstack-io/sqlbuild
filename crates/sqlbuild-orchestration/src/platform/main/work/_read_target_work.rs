//! Read one request as a person reads it: only when it belongs to the location and target they named, failed once it stalled, and a waiting plan with how many plans wait ahead of it.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::stalled_result;
use crate::platform::constants::UNCLAIMED_STEP;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{LocationWork, LocationWorkRecord, StoredLocationWork};
use dagnet_server::platform::models::WorkProgress;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(in crate::platform) async fn read_target_work(
    transaction: ControlTransaction,
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<(ControlTransaction, Option<LocationWorkRecord>, bool), ControlError> {
    let now: DateTime<Utc> = transaction.now;
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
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
        let (transaction, rows) = query(
            transaction,
            "SELECT COUNT(*) AS ahead FROM sqb_location_work w \
         WHERE w.location_id=$1 AND w.target=$2 AND w.completed_at IS NULL AND w.expires_at>$3 \
         AND w.claim_id IS NULL AND w.request_json->'work'->>'kind'='plan' \
         AND (w.requested_at<$4 OR (w.requested_at=$4 AND w.request_id<$5))",
            vec![
                Parameter::Id(location_id),
                Parameter::Text(target.to_owned()),
                Parameter::Time(now),
                Parameter::Time(stored.record.requested_at),
                Parameter::Id(request_id),
            ],
        )
        .await?;
        let ahead = rows.first().and_then(|row| row["ahead"].as_i64());
        (transaction, ahead.unwrap_or(0))
    } else {
        (transaction, 0)
    };
    let stalled = stored.stalled == 1 && stored.record.result_json.is_none();
    Ok((transaction, Some(as_read(stored, (now, ahead))), stalled))
}

/// The step a plan no location has taken shows: how many plans wait ahead of it, when any do.
fn unclaimed_step(ahead: i64) -> String {
    match ahead {
        0 => UNCLAIMED_STEP.to_owned(),
        1 => "Waiting for 1 plan ahead of yours".to_owned(),
        _ => format!("Waiting for {ahead} plans ahead of yours"),
    }
}

/// `stored` with the result it stalled into, or, while it waits, its progress, with `ahead` plans waiting before it while no location has taken it.
fn as_read(stored: StoredLocationWork, (now, ahead): (DateTime<Utc>, i64)) -> LocationWorkRecord {
    let stalled = (stored.stalled == 1 && stored.record.result_json.is_none())
        .then(|| stalled_result(&stored));
    let step: Option<String> = match (&stored.progress_step, stored.claim_id) {
        (Some(step), _) => Some(step.clone()),
        (None, None) => Some(unclaimed_step(ahead)),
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
