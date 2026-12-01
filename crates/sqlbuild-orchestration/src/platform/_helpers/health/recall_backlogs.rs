//! Targets whose finished server runs have waited too long to reach their Recall store, from each target's newest delivery report.

use std::collections::{BTreeMap, BTreeSet};

use chrono::TimeDelta;
use uuid::Uuid;

use crate::platform::constants::{
    RECALL_BACKLOG_GRACE_MINUTES, RECALL_DELIVERY_KIND, RECALL_REPORT_LIMIT,
    RECALL_REPORT_WINDOW_HOURS,
};
use crate::platform::models::{
    ActiveLocation, LocationFact, LocationHealth, LocationSinkRow, RecallBacklog,
};
use crate::store::errors::ControlError;
use crate::store::main::decode_row::decode_row;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// A target is listed while its newest report, within the window, says runs wait and the oldest of them ended longer than the grace period ago; a pass that copies them, or a location that stops reporting, clears it.
pub(crate) async fn recall_backlogs(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<RecallBacklog>), ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query(
        transaction,
        "SELECT occurred_at, payload FROM recall_events WHERE event_type='location_health' \
         AND occurred_at>=$1 AND payload->'report'->'health'->>'kind'=$2 \
         ORDER BY storage_id DESC LIMIT $3",
        vec![
            Parameter::Time(now - TimeDelta::hours(RECALL_REPORT_WINDOW_HOURS)),
            Parameter::Text(RECALL_DELIVERY_KIND.to_owned()),
            Parameter::Integer(RECALL_REPORT_LIMIT),
        ],
    )
    .await?;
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
    let mut seen: BTreeSet<(Uuid, String)> = BTreeSet::new();
    let mut backlogs: Vec<RecallBacklog> = Vec::new();
    for row in rows {
        let row: LocationSinkRow = decode_row(row)?;
        let location_id = row.payload.location_id;
        let target = row.payload.report.target;
        if uncounted(&row.payload.report.health) || !seen.insert((location_id, target.clone())) {
            continue;
        }
        let LocationHealth::RecallDelivery {
            missing,
            oldest_missing_at: Some(oldest_missing_at),
            error,
            ..
        } = row.payload.report.health
        else {
            continue;
        };
        let Some(location_name) = names.get(&location_id) else {
            continue;
        };
        if missing == 0 || oldest_missing_at > waited_since {
            continue;
        }
        backlogs.push(RecallBacklog {
            location_id,
            location_name: location_name.clone(),
            target,
            missing,
            oldest_missing_at,
            error,
            reported_at: row.occurred_at,
            tier: LocationFact::RecallBacklog.problem_tier(),
        });
    }
    backlogs.sort_by(|left, right| {
        (&left.location_name, &left.target).cmp(&(&right.location_name, &right.target))
    });
    Ok((transaction, backlogs))
}

/// A pass that failed before it counted anything says nothing of the backlog, so the last counted report stands.
fn uncounted(health: &LocationHealth) -> bool {
    matches!(
        health,
        LocationHealth::RecallDelivery {
            oldest_missing_at: None,
            error: Some(_),
            ..
        }
    )
}
