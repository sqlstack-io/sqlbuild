//! Plans and republishes whose location stopped reporting fail instead of waiting out their deadline, decided on the database clock.

use chrono::{DateTime, TimeDelta, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::platform::constants::{
    LOCATION_SILENCE_SECONDS, LOCATION_SILENT_CODE, PLAN_PROGRESS_SILENCE_SECONDS,
    REPUBLISH_PROGRESS_SILENCE_SECONDS, STALLED_WORK_PAGE,
};
use crate::platform::models::{
    LocationWork, LocationWorkOutcome, LocationWorkResult, StoredLocationWork,
};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::main::query_records::query_records;
use crate::store::models::{ControlTransaction, Parameter};

/// The columns `StoredLocationWork` reads from `sqb_location_work w`, without `stalled`.
pub(crate) const STORED_WORK_COLUMNS: &str = "w.request_json, w.requested_by, w.requested_at, \
     w.expires_at, w.generation, w.claim_id, w.session_id, w.claimed_until, w.result_json, \
     w.completed_at, w.last_progress_at, w.progress_step";

#[derive(Deserialize)]
struct StalledRow {
    request_id: Uuid,
    #[serde(flatten)]
    work: StoredLocationWork,
}

/// Whether `sqb_location_work w` stalled: progress stopped past its limit, its never-reporting claimant fell silent, or no instance is left to claim it; reads the four `stall_parameters` from `$first` on.
pub(crate) fn stalled_work_sql(first: usize) -> String {
    let now: String = format!("${first}");
    let plan: String = format!("${}", first + 1);
    let republish: String = format!("${}", first + 2);
    let silence: String = format!("${}", first + 3);
    format!(
        "(w.completed_at IS NULL AND w.expires_at>{now} \
         AND w.request_json->'work'->>'kind' IN ('plan','republish') AND ( \
         (w.last_progress_at IS NOT NULL AND ( \
         (w.request_json->'work'->>'kind'='plan' AND w.last_progress_at<{plan}) \
         OR (w.request_json->'work'->>'kind'='republish' AND w.last_progress_at<{republish}))) \
         OR (w.claim_id IS NOT NULL AND w.last_progress_at IS NULL AND NOT EXISTS ( \
         SELECT 1 FROM sqb_location_instances i WHERE i.instance_id=w.session_id AND i.last_seen_at>={silence})) \
         OR (w.claim_id IS NULL AND w.requested_at<{silence} AND NOT EXISTS ( \
         SELECT 1 FROM sqb_location_instances i WHERE i.location_id=w.location_id AND i.target=w.target \
         AND i.last_seen_at>={silence}))))"
    )
}

/// The parameters `stalled_work_sql` reads at `now`.
pub(crate) fn stall_parameters(now: DateTime<Utc>) -> Vec<Parameter> {
    vec![
        Parameter::Time(now),
        Parameter::Time(now - TimeDelta::seconds(PLAN_PROGRESS_SILENCE_SECONDS)),
        Parameter::Time(now - TimeDelta::seconds(REPUBLISH_PROGRESS_SILENCE_SECONDS)),
        Parameter::Time(now - TimeDelta::seconds(LOCATION_SILENCE_SECONDS)),
    ]
}

/// The result stalled `work` finishes with: a plan error report or a failed republish.
pub(crate) fn stalled_result(work: &StoredLocationWork) -> LocationWorkResult {
    let republish: bool = matches!(
        work.record.request_json.work,
        LocationWork::Republish { .. }
    );
    let (noun, again) = if republish {
        ("republish", "republish again")
    } else {
        ("plan", "plan again")
    };
    let message: String = if work.last_progress_at.is_some() {
        let limit: i64 = if republish {
            REPUBLISH_PROGRESS_SILENCE_SECONDS
        } else {
            PLAN_PROGRESS_SILENCE_SECONDS
        };
        let step: String = work
            .progress_step
            .as_deref()
            .map(|step| format!(" (last step: {step})"))
            .unwrap_or_default();
        format!(
            "The location stopped reporting progress on this {noun} for over {limit} seconds{step}; {again}."
        )
    } else if work.claim_id.is_some() {
        format!(
            "The location that took this {noun} has not checked in for over \
             {LOCATION_SILENCE_SECONDS} seconds; {again}."
        )
    } else {
        format!(
            "No sqb location serve has checked in for over {LOCATION_SILENCE_SECONDS} seconds, \
             so nothing took this {noun}; start it and {again}."
        )
    };
    let outcome: LocationWorkOutcome = if republish {
        LocationWorkOutcome::PublishFailed {
            generation: work.record.generation,
            error: message,
        }
    } else {
        LocationWorkOutcome::Plan {
            document: json!({"error": {"code": LOCATION_SILENT_CODE, "message": message}}),
            diffs: Default::default(),
        }
    };
    LocationWorkResult {
        claim_id: Uuid::nil(),
        session_id: work.session_id.unwrap_or_else(Uuid::nil),
        outcome,
    }
}

/// Finish one page of stalled work, of one location target or every one, with its stalled result; how many finished.
pub(crate) async fn fail_stalled_work(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, usize), ControlError> {
    let now: DateTime<Utc> = transaction.now;
    let mut parameters: Vec<Parameter> = stall_parameters(now);
    let scoped: &str = if let Some((location_id, target)) = scope {
        parameters.push(Parameter::Id(location_id));
        parameters.push(Parameter::Text(target.to_owned()));
        " AND w.location_id=$5 AND w.target=$6"
    } else {
        ""
    };
    parameters.push(Parameter::Integer(STALLED_WORK_PAGE));
    let limit: usize = parameters.len();
    let (mut transaction, rows) = query_records::<StalledRow>(
        transaction,
        &format!(
            "SELECT w.request_id, {STORED_WORK_COLUMNS}, 1 AS stalled FROM sqb_location_work w \
             WHERE {}{scoped} ORDER BY w.expires_at, w.request_id LIMIT ${limit}",
            stalled_work_sql(1)
        ),
        parameters,
    )
    .await?;
    let failed: usize = rows.len();
    for row in rows {
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_location_work SET result_json=$2, completed_at=$3 \
             WHERE request_id=$1 AND completed_at IS NULL",
            vec![
                Parameter::Id(row.request_id),
                Parameter::Json(json!(stalled_result(&row.work))),
                Parameter::Time(now),
            ],
        )
        .await?;
    }
    Ok((transaction, failed))
}
