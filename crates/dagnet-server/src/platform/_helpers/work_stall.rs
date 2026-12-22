//! Measure writer holds and evaluate location silence on the same database clock.
use crate::health::constants::LOCATION_SILENCE_SECONDS;
use crate::platform::constants::{
    PLAN_PROGRESS_SILENCE_SECONDS, REPUBLISH_PROGRESS_SILENCE_SECONDS, WORK_PROGRESS_INTERVAL,
};
use chrono::{DateTime, TimeDelta, Utc};
use dagnet_store::store::{
    errors::ControlError,
    main::query_records::query_records,
    models::{ControlTransaction, Parameter},
};
use serde::Deserialize;
use std::time::Duration;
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
        "SELECT ended_at FROM {prefix}writer_holds WHERE singleton=1",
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
    let writer_lock = transaction.store.host().writer_lock;
    let (transaction, rows) = query_records::<HeldRow>(
        transaction,
        "SELECT COALESCE(MAX(EXTRACT(EPOCH FROM clock_timestamp() - a.xact_start)), 0)::float8 AS held \
         FROM pg_locks l JOIN pg_stat_activity a ON a.pid=l.pid \
         WHERE l.locktype='advisory' AND l.granted AND l.classid::bigint=$1 AND l.objid::bigint=$2 \
         AND l.objsubid=2 AND l.pid<>pg_backend_pid() \
         AND l.database=(SELECT oid FROM pg_database WHERE datname=current_database())",
        vec![
            Parameter::Integer(i64::from(writer_lock.0)),
            Parameter::Integer(i64::from(writer_lock.1)),
        ],
    )
    .await?;
    let held: f64 = rows.into_iter().next().map_or(0.0, |row| row.held);
    Ok((transaction, Duration::from_secs_f64(held.max(0.0))))
}

/// Whether `location work w` stalled: progress stopped past its limit, its never-reporting claimant fell silent, or no instance is left to claim it, each only where `window` decides that limit; reads the four `stall_parameters` from `$first` on.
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
         SELECT 1 FROM {{prefix}}location_instances i WHERE i.instance_id=w.session_id AND i.last_silence_at>COALESCE(w.claimed_at,w.requested_at))) \
         OR ({silent} AND w.claim_id IS NOT NULL AND w.last_progress_at IS NULL AND NOT EXISTS ( \
         SELECT 1 FROM {{prefix}}location_instances i WHERE i.instance_id=w.session_id AND i.last_seen_at>={silence})) \
         OR (w.claim_id IS NULL AND EXISTS (SELECT 1 FROM {{prefix}}location_instances i \
         WHERE i.location_id=w.location_id AND i.target=w.target AND i.target_silent_before>w.requested_at)) \
         OR ({silent} AND w.claim_id IS NULL AND w.requested_at<{silence} AND NOT EXISTS ( \
         SELECT 1 FROM {{prefix}}location_instances i WHERE i.location_id=w.location_id AND i.target=w.target \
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
