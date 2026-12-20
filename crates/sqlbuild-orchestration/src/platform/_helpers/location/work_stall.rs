//! Plans and republishes whose location stopped reporting fail instead of waiting out their deadline, decided on the database clock.

use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::platform::_helpers::plans::plan_errors::plan_error_result;
use crate::platform::constants::STALLED_WORK_PAGE;
use crate::platform::constants::{
    LOCATION_SILENCE_SECONDS, LOCATION_SILENT_CODE, PLAN_PROGRESS_SILENCE_SECONDS,
    REPUBLISH_PROGRESS_SILENCE_SECONDS, WORK_PROGRESS_INTERVAL,
};
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{
    LocationWork, LocationWorkOutcome, LocationWorkResult, StoredLocationWork,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Selects the columns `StoredLocationWork` reads from `sqb_location_work w`, without `stalled`.
pub(crate) const STORED_WORK_SELECT: &str = "SELECT w.request_json, w.requested_by, w.requested_at, \
     w.expires_at, w.generation, w.claim_id, w.session_id, w.claimed_until, w.result_json, \
     w.completed_at, w.last_progress_at, w.progress_step";

/// One stalled row `fail_stalled_work` finishes.
#[derive(Deserialize)]
pub(crate) struct StalledRow {
    pub(crate) request_id: Uuid,
    #[serde(flatten)]
    pub(crate) work: StoredLocationWork,
}

/// When stalls are decided: at `now`, and only for the limits a long writer hold can no longer explain.
pub(crate) struct StallWindow {
    now: DateTime<Utc>,
    /// A writer hold longer than the progress ping interval is in progress, or this transaction waited one out.
    busy: bool,
    /// When the last such hold any server process recorded ended, on the database clock.
    ended_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct HeldRow {
    held: f64,
}

#[derive(Deserialize)]
struct EndedRow {
    ended_at: DateTime<Utc>,
}

impl StallWindow {
    /// Whether silence longer than `seconds` stalls work: no long writer hold is in progress or was just waited out, and none ended within `seconds`, since pings waited for it.
    fn decides(&self, seconds: i64) -> bool {
        let since: DateTime<Utc> = self.now - TimeDelta::seconds(seconds);
        !self.busy && self.ended_at.is_none_or(|ended_at| ended_at < since)
    }
}

/// The stall window of `transaction`: the one check both writers, which fail and fence stalled work, and reads use.
pub(crate) async fn stall_window(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, StallWindow), ControlError> {
    let now: DateTime<Utc> = transaction.now;
    let seen: Duration = transaction.seen_hold;
    let (transaction, held) = postgres_hold(transaction).await?;
    let (transaction, ended) = query_records::<EndedRow>(
        transaction,
        "SELECT ended_at FROM sqb_writer_holds WHERE singleton=1",
        vec![],
    )
    .await?;
    let window = StallWindow {
        now,
        busy: seen.max(held) > WORK_PROGRESS_INTERVAL,
        ended_at: ended.into_iter().next().map(|row| row.ended_at),
    };
    Ok((transaction, window))
}

/// How long the PostgreSQL writer-lock holder's transaction has run; zero on SQLite, whose holder `begin` saw through its gate.
async fn postgres_hold(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Duration), ControlError> {
    if !transaction.is_postgres() {
        return Ok((transaction, Duration::ZERO));
    }
    let (transaction, rows) = query_records::<HeldRow>(
        transaction,
        "SELECT COALESCE(MAX(EXTRACT(EPOCH FROM clock_timestamp() - a.xact_start)), 0)::float8 AS held \
         FROM pg_locks l JOIN pg_stat_activity a ON a.pid=l.pid \
         WHERE l.locktype='advisory' AND l.granted AND l.classid::bigint=$1 AND l.objid::bigint=$2 \
         AND l.objsubid=2 AND l.pid<>pg_backend_pid() \
         AND l.database=(SELECT oid FROM pg_database WHERE datname=current_database())",
        vec![
            Parameter::Integer(i64::from(SQLBUILD_STORE_HOST.writer_lock.0)),
            Parameter::Integer(i64::from(SQLBUILD_STORE_HOST.writer_lock.1)),
        ],
    )
    .await?;
    let held: f64 = rows.into_iter().next().map_or(0.0, |row| row.held);
    Ok((transaction, Duration::from_secs_f64(held.max(0.0))))
}

/// Whether `sqb_location_work w` stalled: progress stopped past its limit, its never-reporting claimant fell silent, or no instance is left to claim it, each only where `window` decides that limit; reads the four `stall_parameters` from `$first` on.
pub(crate) fn stalled_work_sql(first: usize, window: &StallWindow) -> String {
    let now: String = format!("${first}");
    let plan: String = format!("${}", first + 1);
    let republish: String = format!("${}", first + 2);
    let silence: String = format!("${}", first + 3);
    let decides = |seconds: i64| {
        if window.decides(seconds) {
            "1=1"
        } else {
            "1=0"
        }
    };
    let (plans, republishes, silent) = (
        decides(PLAN_PROGRESS_SILENCE_SECONDS),
        decides(REPUBLISH_PROGRESS_SILENCE_SECONDS),
        decides(LOCATION_SILENCE_SECONDS),
    );
    format!(
        "(w.completed_at IS NULL AND w.expires_at>{now} \
         AND w.request_json->'work'->>'kind' IN ('plan','republish') AND ( \
         (w.last_progress_at IS NOT NULL AND ( \
         ({plans} AND w.request_json->'work'->>'kind'='plan' AND w.last_progress_at<{plan}) \
         OR ({republishes} AND w.request_json->'work'->>'kind'='republish' AND w.last_progress_at<{republish}))) \
         OR (w.claim_id IS NOT NULL AND w.last_progress_at IS NULL AND EXISTS ( \
         SELECT 1 FROM sqb_location_instances i WHERE i.instance_id=w.session_id AND i.last_silence_at>COALESCE(w.claimed_at,w.requested_at))) \
         OR ({silent} AND w.claim_id IS NOT NULL AND w.last_progress_at IS NULL AND NOT EXISTS ( \
         SELECT 1 FROM sqb_location_instances i WHERE i.instance_id=w.session_id AND i.last_seen_at>={silence})) \
         OR (w.claim_id IS NULL AND EXISTS (SELECT 1 FROM sqb_location_instances i \
         WHERE i.location_id=w.location_id AND i.target=w.target AND i.target_silent_before>w.requested_at)) \
         OR ({silent} AND w.claim_id IS NULL AND w.requested_at<{silence} AND NOT EXISTS ( \
         SELECT 1 FROM sqb_location_instances i WHERE i.location_id=w.location_id AND i.target=w.target \
         AND i.last_seen_at>={silence}))))"
    )
}

/// The parameters `stalled_work_sql` reads in `window`.
pub(crate) fn stall_parameters(window: &StallWindow) -> Vec<Parameter> {
    let now: DateTime<Utc> = window.now;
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
    let session_id: Uuid = work.session_id.unwrap_or_else(Uuid::nil);
    if !republish {
        return plan_error_result(
            session_id,
            json!({"code": LOCATION_SILENT_CODE, "message": message}),
        );
    }
    LocationWorkResult {
        claim_id: Uuid::nil(),
        session_id,
        outcome: LocationWorkOutcome::PublishFailed {
            generation: work.record.generation,
            error: message,
        },
    }
}
pub(crate) async fn stalled_rows(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, Vec<StalledRow>), ControlError> {
    let (transaction, window) = stall_window(transaction).await?;
    let mut parameters: Vec<Parameter> = stall_parameters(&window);
    let scoped: &str = if let Some((location_id, target)) = scope {
        parameters.push(Parameter::Id(location_id));
        parameters.push(Parameter::Text(target.to_owned()));
        " AND w.location_id=$5 AND w.target=$6"
    } else {
        ""
    };
    parameters.push(Parameter::Integer(STALLED_WORK_PAGE));
    let limit: usize = parameters.len();
    query_records::<StalledRow>(
        transaction,
        &format!(
            "{STORED_WORK_SELECT}, w.request_id, 1 AS stalled FROM sqb_location_work w \
             WHERE {}{scoped} ORDER BY w.expires_at, w.request_id LIMIT ${limit}",
            stalled_work_sql(1, &window)
        ),
        parameters,
    )
    .await
}
/// Recheck a newly observed stall under the writer before showing a terminal result.
pub(in crate::platform) async fn fence_stall(
    store: &ControlStore,
    scope: (Uuid, &str, Uuid),
) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = transaction.now;
    let (mut transaction, record, stalled) = read_target_work(transaction, scope).await?;
    if stalled && let Some(record) = &record {
        (transaction, _) = query(transaction,
            "UPDATE sqb_location_work SET result_json=$2, completed_at=$3 WHERE request_id=$1 AND completed_at IS NULL",
            vec![Parameter::Id(scope.2), Parameter::Json(serde_json::json!(record.result_json)), Parameter::Time(now)]).await?;
    }
    commit(transaction).await
}
