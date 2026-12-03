//! Runs whose log retention deletes before the target's Recall store holds them, recorded once each so the gap in the store is known.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::platform::constants::RECALL_DELIVERY_KIND;
use crate::platform::main::health::record_trigger_problem::record_trigger_problem;
use crate::platform::models::{ExpiredClaim, LocationHealth, LocationSinkRow, PlatformEvent};
use crate::store::errors::ControlError;
use crate::store::main::query_records::query_records;
use crate::store::models::{ControlTransaction, Parameter};

/// Record each expired run of a target that copies Recall to its own store and that its latest counting report, made after the run ended, doesn't show as held. A pass copies the oldest run first and a store only gains rows, so that report holds every run that ended before its oldest missing one; with no such report, the run is lost.
pub(crate) async fn record_lost_runs(
    mut transaction: ControlTransaction,
    expired: &[ExpiredClaim],
) -> Result<ControlTransaction, ControlError> {
    let mut reports: BTreeMap<(Uuid, String), Option<LocationSinkRow>> = BTreeMap::new();
    for claim in expired.iter().filter(|claim| claim.delivering == 1) {
        let key = (claim.location_id, claim.target.clone());
        if !reports.contains_key(&key) {
            let latest;
            (transaction, latest) = latest_count(transaction, &key, claim.ended_at).await?;
            reports.insert(key.clone(), latest);
        }
        if held(reports.get(&key).and_then(Option::as_ref), claim.ended_at) {
            continue;
        }
        let lost = PlatformEvent::RecallRunLost {
            location_id: claim.location_id,
            target: claim.target.clone(),
            run_id: claim.run_id,
            job_key: claim.job_key.clone(),
            ended_at: claim.ended_at,
        };
        transaction = record_trigger_problem(transaction, (lost, None, None)).await?;
    }
    Ok(transaction)
}

/// Whether the report, made after the run ended, counted no missing run that ended as early as it did.
fn held(report: Option<&LocationSinkRow>, ended_at: DateTime<Utc>) -> bool {
    let Some(report) = report.filter(|report| report.occurred_at > ended_at) else {
        return false;
    };
    match report.payload.report.health {
        LocationHealth::RecallDelivery {
            oldest_missing_at, ..
        } => oldest_missing_at.is_none_or(|oldest| oldest > ended_at),
        _ => false,
    }
}

/// The target's newest delivery report since `since` that counted the runs its store lacked: one that finished, or stopped after counting them.
async fn latest_count(
    transaction: ControlTransaction,
    (location_id, target): &(Uuid, String),
    since: DateTime<Utc>,
) -> Result<(ControlTransaction, Option<LocationSinkRow>), ControlError> {
    let (transaction, rows): (ControlTransaction, Vec<LocationSinkRow>) = query_records(
        transaction,
        "SELECT occurred_at, payload FROM recall_events WHERE event_type='location_health' \
         AND occurred_at>$1 AND payload->>'location_id'=$2 AND payload->'report'->>'target'=$3 \
         AND payload->'report'->'health'->>'kind'=$4 \
         AND (payload->'report'->'health'->>'error' IS NULL \
         OR payload->'report'->'health'->>'oldest_missing_at' IS NOT NULL) \
         ORDER BY storage_id DESC LIMIT 1",
        vec![
            Parameter::Time(since),
            Parameter::Text(location_id.to_string()),
            Parameter::Text(target.clone()),
            Parameter::Text(RECALL_DELIVERY_KIND.to_owned()),
        ],
    )
    .await?;
    Ok((transaction, rows.into_iter().next()))
}
