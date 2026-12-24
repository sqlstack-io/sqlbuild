//! Runs whose log retention deletes before the target's Recall store holds them, recorded once each so the gap in the store is known.

use std::collections::BTreeMap;

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::platform::constants::{RECALL_DELIVERY_KIND, RECALL_DELIVERY_REPLY_SECONDS};
use crate::platform::main::health::record_trigger_problem::record_trigger_problem;
use crate::platform::models::{ExpiredClaim, LocationHealth, LocationSinkRow};
use crate::platform::types::PlatformEvent;
use crate::run_core::runs::constants::{
    RECALL_DELIVERY_PRUNE_EDGE_HOURS, RECALL_DELIVERY_PRUNE_LAG_HOURS, RECALL_DELIVERY_RECENT_HOURS,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// A pass that copied everything it could.
const SUCCEEDED: &str = "payload->'report'->'health'->>'error' IS NULL";
/// A pass that counted what the store lacked, including one that stopped after counting; one that could not read the store counts every listed run as missing.
const COUNTED: &str = "(payload->'report'->'health'->>'error' IS NULL \
     OR payload->'report'->'health'->>'oldest_missing_at' IS NOT NULL)";

/// Record each expired run of a target that copies Recall to its own store and that no report shows as held: neither its latest successful report nor its latest counting report, made after the run ended, nor the counting reports made while it was recent and while it was near its prune date, `kept` after it ended. A pass reads every recent run and every run near its prune date oldest first, and a store only gains rows, so a report holds every run it read that ended before its oldest missing one; the latest successful report keeps a store that broke since from losing runs it held, the others keep a location that went quiet or retention that ran late from losing runs it copied, and with no report the run is lost.
pub(crate) async fn record_lost_runs(
    mut transaction: ControlTransaction,
    expired: &[ExpiredClaim],
    kept: TimeDelta,
) -> Result<ControlTransaction, ControlError> {
    let mut reports: BTreeMap<(Uuid, String), Vec<LocationSinkRow>> = BTreeMap::new();
    for claim in expired.iter().filter(|claim| claim.delivering == 1) {
        let key = (claim.location_id, claim.target.clone());
        if !reports.contains_key(&key) {
            let since = expired
                .iter()
                .filter(|other| {
                    other.location_id == claim.location_id && other.target == claim.target
                })
                .map(|other| other.ended_at)
                .min()
                .unwrap_or(claim.ended_at);
            let mut latest: Vec<LocationSinkRow> = Vec::new();
            for counted in [SUCCEEDED, COUNTED] {
                let report;
                (transaction, report) = latest_report(transaction, (&key, counted), since).await?;
                latest.extend(report);
            }
            reports.insert(key.clone(), latest);
        }
        if reports
            .get(&key)
            .is_some_and(|latest| latest.iter().any(|report| held(report, claim.ended_at)))
        {
            continue;
        }
        let reply = TimeDelta::seconds(i64::from(RECALL_DELIVERY_REPLY_SECONDS));
        let recent: Option<LocationSinkRow>;
        (transaction, recent) = report_between(
            transaction,
            (&key, claim.ended_at + reply),
            claim.ended_at + TimeDelta::hours(RECALL_DELIVERY_RECENT_HOURS),
        )
        .await?;
        if recent.is_some_and(|report| had(&report, claim.ended_at)) {
            continue;
        }
        let pruning: Option<LocationSinkRow>;
        (transaction, pruning) = report_between(
            transaction,
            (
                &key,
                claim.ended_at + kept - TimeDelta::hours(RECALL_DELIVERY_PRUNE_EDGE_HOURS) + reply,
            ),
            claim.ended_at + kept + TimeDelta::hours(RECALL_DELIVERY_PRUNE_LAG_HOURS),
        )
        .await?;
        if pruning.is_some_and(|report| held(&report, claim.ended_at)) {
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

/// Whether the report's pass listed the run near its prune date and counted no missing run that ended as early as it did. The pass listed its runs no earlier than its reply bound before the report arrived, so a run that ended after that may have been missing from its listing. A pass that names the server's `run_log_days` it listed with read the runs near their prune date only from just before that cutoff up to the edge past it; one that names none listed every run.
fn held(report: &LocationSinkRow, ended_at: DateTime<Utc>) -> bool {
    let listed_by: DateTime<Utc> =
        report.occurred_at - TimeDelta::seconds(i64::from(RECALL_DELIVERY_REPLY_SECONDS));
    if listed_by <= ended_at {
        return false;
    }
    match report.payload.report.health {
        LocationHealth::RecallDelivery { run_log_days, .. } => {
            run_log_days.is_none_or(|days| {
                let kept = TimeDelta::days(i64::from(days));
                ended_at
                    >= report.occurred_at - kept - TimeDelta::hours(RECALL_DELIVERY_PRUNE_LAG_HOURS)
                    && ended_at
                        < listed_by - kept + TimeDelta::hours(RECALL_DELIVERY_PRUNE_EDGE_HOURS)
            }) && had(report, ended_at)
        }
        _ => false,
    }
}

/// Whether the report's pass, having listed the run, counted no missing run that ended as early as it did.
fn had(report: &LocationSinkRow, ended_at: DateTime<Utc>) -> bool {
    match report.payload.report.health {
        LocationHealth::RecallDelivery {
            oldest_missing_at, ..
        } => oldest_missing_at.is_none_or(|oldest| oldest > ended_at),
        _ => false,
    }
}

/// The target's newest counting report that arrived after `after` and by `until`, read from the location's invocations of the days between, whose names sort by day.
async fn report_between(
    transaction: ControlTransaction,
    ((location_id, target), after): (&(Uuid, String), DateTime<Utc>),
    until: DateTime<Utc>,
) -> Result<(ControlTransaction, Option<LocationSinkRow>), ControlError> {
    let day =
        |at: DateTime<Utc>| Parameter::Text(format!("location/{location_id}/{}", at.date_naive()));
    let (transaction, rows): (ControlTransaction, Vec<LocationSinkRow>) = query_records(
        transaction,
        &format!(
            "SELECT occurred_at, payload FROM recall_events WHERE invocation_id>=$1 AND invocation_id<=$2 \
             AND event_type='location_health' AND occurred_at>$3 AND occurred_at<=$4 \
             AND payload->>'location_id'=$5 AND payload->'report'->>'target'=$6 \
             AND payload->'report'->'health'->>'kind'=$7 AND {COUNTED} \
             ORDER BY occurred_at DESC LIMIT 1"
        ),
        vec![
            day(after),
            day(until),
            Parameter::Time(after),
            Parameter::Time(until),
            Parameter::Text(location_id.to_string()),
            Parameter::Text(target.clone()),
            Parameter::Text(RECALL_DELIVERY_KIND.to_owned()),
        ],
    )
    .await?;
    Ok((transaction, rows.into_iter().next()))
}

/// The target's newest delivery report since `since` that matches `counted`.
async fn latest_report(
    transaction: ControlTransaction,
    ((location_id, target), counted): (&(Uuid, String), &str),
    since: DateTime<Utc>,
) -> Result<(ControlTransaction, Option<LocationSinkRow>), ControlError> {
    let (transaction, rows): (ControlTransaction, Vec<LocationSinkRow>) = query_records(
        transaction,
        &format!(
            "SELECT occurred_at, payload FROM recall_events WHERE event_type='location_health' \
             AND occurred_at>$1 AND payload->>'location_id'=$2 AND payload->'report'->>'target'=$3 \
             AND payload->'report'->'health'->>'kind'=$4 AND {counted} \
             ORDER BY storage_id DESC LIMIT 1"
        ),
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
