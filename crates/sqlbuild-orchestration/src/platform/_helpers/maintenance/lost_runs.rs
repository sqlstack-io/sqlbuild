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
use crate::run_core::runs::main::recall_delivery::previous_slice::previous_slice;
use crate::run_core::runs::main::recall_delivery::slice_listed_from::slice_listed_from;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// How long one of the day's 288 listings runs, which brackets the reports that read a run's slice.
const SLICE_REPORT_SECONDS: i64 = 300;
/// At most this many reports of those listings, newest first.
const SLICE_REPORTS: i64 = 8;

/// A pass that copied everything it could.
const SUCCEEDED: &str = "payload->'report'->'health'->>'error' IS NULL";
/// A pass that counted what the store lacked, including one that stopped after counting; one that could not read the store counts every listed run as missing.
const COUNTED: &str = "(payload->'report'->'health'->>'error' IS NULL \
     OR payload->'report'->'health'->>'oldest_missing_at' IS NOT NULL)";

/// Record each expired run of a target that copies Recall to its own store and that no report shows as held: neither its latest successful report nor its latest counting report, made after the run ended, nor the counting reports made while it was recent, while it was near its prune date, `kept` after it ended, or by a listing that read it in the daily slice. A pass reads every recent run and every run near its prune date oldest first, and a store only gains rows, so a report holds every run it read that ended before its oldest missing one; the latest successful report keeps a store that broke since from losing runs it held, the others keep a location that went quiet, retention that ran late or was shortened, or a server that was down from losing runs it copied, and with no report the run is lost.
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
        let latest: &[LocationSinkRow] = reports.get(&key).map_or(&[], Vec::as_slice);
        let shown: bool;
        (transaction, shown) =
            shown_by_lookups(transaction, (&key, claim.ended_at), (kept, latest)).await?;
        if shown {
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

/// Whether a report other than the latest ones shows the store had the run that ended at `ended_at`: the counting report made while it was recent, the one made near its prune date, `kept` after it ended, or one whose listing read it in the daily slice, found from the retention start the latest report names.
async fn shown_by_lookups(
    transaction: ControlTransaction,
    (key, ended_at): (&(Uuid, String), DateTime<Utc>),
    (kept, latest): (TimeDelta, &[LocationSinkRow]),
) -> Result<(ControlTransaction, bool), ControlError> {
    let reply = TimeDelta::seconds(i64::from(RECALL_DELIVERY_REPLY_SECONDS));
    let (transaction, recent) = reports_between(
        transaction,
        (key, ended_at + reply),
        (ended_at + TimeDelta::hours(RECALL_DELIVERY_RECENT_HOURS), 1),
    )
    .await?;
    if recent.iter().any(|report| had(report, ended_at)) {
        return Ok((transaction, true));
    }
    let (transaction, pruning) = reports_between(
        transaction,
        (
            key,
            ended_at + kept - TimeDelta::hours(RECALL_DELIVERY_PRUNE_EDGE_HOURS) + reply,
        ),
        (
            ended_at + kept + TimeDelta::hours(RECALL_DELIVERY_PRUNE_LAG_HOURS),
            1,
        ),
    )
    .await?;
    if pruning.iter().any(|report| held(report, ended_at)) {
        return Ok((transaction, true));
    }
    let (transaction, sliced) = slice_reports(transaction, (key, ended_at), latest).await?;
    let shown = sliced.iter().any(|report| read_in_slice(report, ended_at));
    Ok((transaction, shown))
}

/// The counting reports that arrived while the listings reading the run's slice as the one before their own ran, on the day of the latest report that names its retention start and the day before; none when no latest report names it.
async fn slice_reports(
    mut transaction: ControlTransaction,
    (key, ended_at): (&(Uuid, String), DateTime<Utc>),
    latest: &[LocationSinkRow],
) -> Result<(ControlTransaction, Vec<LocationSinkRow>), ControlError> {
    let Some((reported_at, since)) = latest.iter().find_map(retention_start) else {
        return Ok((transaction, Vec::new()));
    };
    let today: DateTime<Utc> = reported_at
        .date_naive()
        .and_time(chrono::NaiveTime::MIN)
        .and_utc();
    let slice = TimeDelta::seconds(SLICE_REPORT_SECONDS);
    let mut found: Vec<LocationSinkRow> = Vec::new();
    for day in [today, today - TimeDelta::days(1)] {
        let Some(from) = slice_listed_from(ended_at, reported_at - since, day) else {
            continue;
        };
        let rows: Vec<LocationSinkRow>;
        (transaction, rows) = reports_between(
            transaction,
            (key, from - slice),
            (from + slice * 3, SLICE_REPORTS),
        )
        .await?;
        found.extend(rows);
    }
    Ok((transaction, found))
}

/// When a report arrived and the retention start its pass listed from, when it names one.
fn retention_start(report: &LocationSinkRow) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    match report.payload.report.health {
        LocationHealth::RecallDelivery {
            since: Some(since), ..
        } => Some((report.occurred_at, since)),
        _ => None,
    }
}

/// Whether the report's rolling listing read the run in the slice before its own and counted no missing run that ended as early as it did.
fn read_in_slice(report: &LocationSinkRow, ended_at: DateTime<Utc>) -> bool {
    let listed_by: DateTime<Utc> =
        report.occurred_at - TimeDelta::seconds(i64::from(RECALL_DELIVERY_REPLY_SECONDS));
    match report.payload.report.health {
        LocationHealth::RecallDelivery {
            since: Some(since),
            run_log_days: Some(_),
            ..
        } => {
            since <= ended_at
                && ended_at < listed_by
                && previous_slice(report.occurred_at, since)
                    .is_some_and(|(start, end)| start <= ended_at && ended_at < end)
                && had(report, ended_at)
        }
        _ => false,
    }
}

/// The target's newest counting reports, at most `limit`, that arrived after `after` and by `until`, read from the location's invocations of the days between, whose names sort by day.
async fn reports_between(
    transaction: ControlTransaction,
    ((location_id, target), after): (&(Uuid, String), DateTime<Utc>),
    (until, limit): (DateTime<Utc>, i64),
) -> Result<(ControlTransaction, Vec<LocationSinkRow>), ControlError> {
    let day =
        |at: DateTime<Utc>| Parameter::Text(format!("location/{location_id}/{}", at.date_naive()));
    query_records(
        transaction,
        &format!(
            "SELECT occurred_at, payload FROM recall_events WHERE invocation_id>=$1 AND invocation_id<=$2 \
             AND event_type='location_health' AND occurred_at>$3 AND occurred_at<=$4 \
             AND payload->>'location_id'=$5 AND payload->'report'->>'target'=$6 \
             AND payload->'report'->'health'->>'kind'=$7 AND {COUNTED} \
             ORDER BY occurred_at DESC LIMIT $8"
        ),
        vec![
            day(after),
            day(until),
            Parameter::Time(after),
            Parameter::Time(until),
            Parameter::Text(location_id.to_string()),
            Parameter::Text(target.clone()),
            Parameter::Text(RECALL_DELIVERY_KIND.to_owned()),
            Parameter::Integer(limit),
        ],
    )
    .await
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
