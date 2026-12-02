//! Targets whose Recall delivery needs attention, from each target's own delivery reports: finished runs that waited too long for the store, or passes that keep failing.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::platform::constants::{
    RECALL_BACKLOG_GRACE_MINUTES, RECALL_DELIVERY_KIND, RECALL_REPORT_WINDOW_HOURS,
};
use crate::platform::models::{
    ActiveLocation, LocationFact, LocationHealth, LocationSinkRow, RecallBacklog,
    RecallDeliveryTarget,
};
use crate::store::errors::ControlError;
use crate::store::main::decode_row::decode_row;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Every target that reported within the window, each from its own reports, so a busy target never pushes out a failing one. A target is listed while its oldest waiting run ended longer than the grace period ago, or while no pass has succeeded for longer than that; a pass that copies everything, or a location that stops reporting, clears it.
pub(crate) async fn recall_backlogs(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<RecallBacklog>), ControlError> {
    let now = transaction.now;
    let window_start = now - TimeDelta::hours(RECALL_REPORT_WINDOW_HOURS);
    let (transaction, rows) = query(
        transaction,
        "SELECT payload->>'location_id' AS location_id, payload->'report'->>'target' AS target, \
         MAX(storage_id) AS latest_id, \
         MAX(CASE WHEN payload->'report'->'health'->>'error' IS NULL \
           OR payload->'report'->'health'->>'oldest_missing_at' IS NOT NULL THEN storage_id END) \
           AS counted_id, \
         MAX(CASE WHEN payload->'report'->'health'->>'error' IS NULL THEN occurred_at END) \
           AS succeeded_at, \
         MIN(occurred_at) AS first_at \
         FROM recall_events WHERE event_type='location_health' AND occurred_at>=$1 \
         AND payload->'report'->'health'->>'kind'=$2 GROUP BY 1, 2",
        vec![
            Parameter::Time(window_start),
            Parameter::Text(RECALL_DELIVERY_KIND.to_owned()),
        ],
    )
    .await?;
    let targets: Vec<RecallDeliveryTarget> =
        rows.into_iter().map(decode_row).collect::<Result<_, _>>()?;
    let wanted: BTreeSet<i64> = targets
        .iter()
        .flat_map(|target| [Some(target.latest_id), target.counted_id])
        .flatten()
        .collect();
    let (transaction, reports) = stored_reports(transaction, window_start, &wanted).await?;
    let (transaction, locations) = query(
        transaction,
        "SELECT location_id, name FROM sqb_locations WHERE archived_at IS NULL",
        vec![],
    )
    .await?;
    let mut names: BTreeMap<Uuid, String> = BTreeMap::new();
    for location in locations {
        let location: ActiveLocation = decode_row(location)?;
        names.insert(location.location_id, location.name);
    }
    let waited_since = now - TimeDelta::minutes(RECALL_BACKLOG_GRACE_MINUTES);
    let mut backlogs: Vec<RecallBacklog> = targets
        .iter()
        .filter_map(|target| backlog(target, (&reports, &names), waited_since))
        .collect();
    backlogs.sort_by(|left, right| {
        (&left.location_name, &left.target).cmp(&(&right.location_name, &right.target))
    });
    Ok((transaction, backlogs))
}

/// The target's problem, if any: its newest report says whether passes fail and since when no pass has succeeded, and its newest counting report says how many runs wait.
fn backlog(
    target: &RecallDeliveryTarget,
    (reports, names): (&BTreeMap<i64, LocationSinkRow>, &BTreeMap<Uuid, String>),
    waited_since: DateTime<Utc>,
) -> Option<RecallBacklog> {
    let location_name = names.get(&target.location_id)?;
    let latest = reports.get(&target.latest_id)?;
    let LocationHealth::RecallDelivery { error, .. } = &latest.payload.report.health else {
        return None;
    };
    let (missing, oldest_missing_at) = target
        .counted_id
        .and_then(|id| reports.get(&id))
        .and_then(|counted| match counted.payload.report.health {
            LocationHealth::RecallDelivery {
                missing,
                oldest_missing_at,
                ..
            } => Some((Some(missing), oldest_missing_at)),
            _ => None,
        })
        .unwrap_or((None, None));
    let failing_since: Option<DateTime<Utc>> = error
        .as_ref()
        .map(|_| target.succeeded_at.unwrap_or(target.first_at));
    let waited = missing.is_some_and(|missing| missing > 0)
        && oldest_missing_at.is_some_and(|oldest| oldest <= waited_since);
    let failing = failing_since.is_some_and(|since| since <= waited_since);
    (waited || failing).then(|| RecallBacklog {
        location_id: target.location_id,
        location_name: location_name.clone(),
        target: target.target.clone(),
        missing,
        oldest_missing_at,
        failing_since,
        error: error.clone(),
        reported_at: latest.occurred_at,
        tier: LocationFact::RecallBacklog.problem_tier(),
    })
}

/// The stored delivery reports with these storage IDs, by ID; the type and window bound the lookup to the health events index, since `storage_id` has no index of its own on PostgreSQL.
async fn stored_reports(
    transaction: ControlTransaction,
    window_start: DateTime<Utc>,
    ids: &BTreeSet<i64>,
) -> Result<(ControlTransaction, BTreeMap<i64, LocationSinkRow>), ControlError> {
    if ids.is_empty() {
        return Ok((transaction, BTreeMap::new()));
    }
    let placeholders: Vec<String> = (2..=ids.len() + 1)
        .map(|index| format!("${index}"))
        .collect();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT storage_id, occurred_at, payload FROM recall_events \
             WHERE event_type='location_health' AND occurred_at>=$1 AND storage_id IN ({})",
            placeholders.join(",")
        ),
        std::iter::once(Parameter::Time(window_start))
            .chain(ids.iter().map(|id| Parameter::Integer(*id)))
            .collect(),
    )
    .await?;
    let mut reports: BTreeMap<i64, LocationSinkRow> = BTreeMap::new();
    for row in rows {
        let id = row
            .get("storage_id")
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| ControlError::Invalid("a stored report has no storage ID".into()))?;
        reports.insert(id, decode_row(row)?);
    }
    Ok((transaction, reports))
}
