//! Heartbeats refresh one instance and fence overdue progress before a later hold can excuse it.

use serde_json::json;
use uuid::Uuid;

use crate::health::constants::LOCATION_SILENCE_SECONDS;
use crate::platform::_helpers::postgres_heartbeat::refresh;
use crate::platform::constants::WORK_PROGRESS_INTERVAL;
use crate::platform::types::HeartbeatReport;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::Parameter;
use dagnet_store::store::models::TransactionMode;

pub async fn location_heartbeat<R: HeartbeatReport>(
    store: &ControlStore,
    location_id: Uuid,
    report: &R,
    clock: fn() -> Option<chrono::DateTime<chrono::Utc>>,
) -> Result<bool, ControlError> {
    let mode = match store {
        ControlStore::Postgres(pool) => {
            let (notified, overdue) = ControlStore::after_rotation(pool, || {
                ControlStore::answered_within(
                    ControlStore::write_deadline(),
                    refresh(pool, location_id, report, clock),
                )
            })
            .await?;
            if notified != 0 {
                return Ok(true);
            }
            if overdue {
                TransactionMode::Write
            } else {
                TransactionMode::Read
            }
        }
        ControlStore::Sqlite(_) => TransactionMode::Write,
    };
    check_and_refresh(store, location_id, report, mode).await
}

async fn check_and_refresh<R: HeartbeatReport>(
    store: &ControlStore,
    location_id: Uuid,
    report: &R,
    mode: TransactionMode,
) -> Result<bool, ControlError> {
    let transaction = begin(store, mode).await?;
    let (transaction, rows) = query(transaction,
        "SELECT instance.location_id AS instance_location, instance.health_json AS report \
         FROM {prefix}locations location LEFT JOIN {prefix}location_instances instance ON instance.instance_id=$1 \
         WHERE location.location_id=$2 AND location.archived_at IS NULL",
        vec![Parameter::Id(report.session_id()), Parameter::Id(location_id)]).await?;
    let row = rows
        .first()
        .ok_or_else(|| ControlError::Invalid("active location is required".into()))?;
    if let Some(previous) = row.get("report").filter(|value| !value.is_null()) {
        let previous: R = serde_json::from_value(previous.clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        if row.get("instance_location") != Some(&json!(location_id))
            || previous.target() != report.target()
        {
            return Err(ControlError::Invalid(
                "location instance belongs to another scope".into(),
            ));
        }
        if previous == *report {
            commit(transaction).await?;
            return Ok(false);
        }
        if previous.event_id() == report.event_id() {
            return Err(ControlError::Invalid(
                "location health event ID already has different content".into(),
            ));
        }
    }
    if mode == TransactionMode::Read {
        commit(transaction).await?;
        return Ok(false);
    }
    write_heartbeat(transaction, location_id, report).await
}

async fn write_heartbeat<R: HeartbeatReport>(
    transaction: dagnet_store::store::models::ControlTransaction,
    location_id: Uuid,
    report: &R,
) -> Result<bool, ControlError> {
    let transaction = report.fence_overdue(transaction, location_id).await?;
    let now = transaction.now;
    let cutoff = now - chrono::TimeDelta::seconds(LOCATION_SILENCE_SECONDS);
    let waited = transaction.seen_hold > WORK_PROGRESS_INTERVAL;
    let (mut transaction, updated) = query(transaction,
        "INSERT INTO {prefix}location_instances AS i (instance_id, location_id, target, last_seen_at, health_json, target_silent_before) \
         VALUES ($1, $2, $3, $4, $5, CASE WHEN NOT $7 AND NOT EXISTS \
         (SELECT 1 FROM {prefix}writer_holds WHERE singleton=1 AND ended_at>=$6) AND NOT EXISTS \
         (SELECT 1 FROM {prefix}location_instances WHERE location_id=$2 AND target=$3 AND last_seen_at>=$6) THEN $6 END) \
         ON CONFLICT (instance_id) DO UPDATE SET last_seen_at=CASE WHEN i.last_seen_at>$4 THEN i.last_seen_at ELSE $4 END, health_json=$5, \
         target_silent_before=COALESCE(excluded.target_silent_before,i.target_silent_before), \
         last_silence_at=CASE WHEN i.last_seen_at<$6 AND NOT $7 AND NOT EXISTS \
         (SELECT 1 FROM {prefix}writer_holds WHERE singleton=1 AND ended_at>=$6) THEN $4 ELSE i.last_silence_at END \
         WHERE i.location_id=$2 AND i.target=$3 AND i.health_json->>'event_id' <> excluded.health_json->>'event_id' RETURNING instance_id",
        vec![Parameter::Id(report.session_id()), Parameter::Id(location_id), Parameter::Text(report.target().to_owned()),
             Parameter::Time(now), Parameter::Json(json!(report)), Parameter::Time(cutoff), Parameter::Boolean(waited)]).await?;
    if updated.is_empty() {
        return Err(ControlError::Invalid(
            "location instance changed during heartbeat".into(),
        ));
    }
    transaction.changes.insert(report.change(location_id));
    commit(transaction).await?;
    Ok(true)
}
