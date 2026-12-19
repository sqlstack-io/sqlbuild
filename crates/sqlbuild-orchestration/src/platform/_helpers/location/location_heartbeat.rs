//! Heartbeats refresh one instance and notify its observers. Polls and the watchdog own stalled work.

use dagnet_core::digest::main::sha256_hex::sha256_hex;
use serde_json::json;
use uuid::Uuid;

use crate::changes::models::Change;
use crate::changes::models::ChangeMessage;
use crate::changes::models::ChangeTopic;
use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::platform::constants::{LOCATION_SILENCE_SECONDS, WORK_PROGRESS_INTERVAL};
use crate::platform::models::LocationHealthReport;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::Parameter;
use dagnet_store::store::models::TransactionMode;

pub(crate) async fn location_heartbeat(
    store: &ControlStore,
    location_id: Uuid,
    report: &LocationHealthReport,
) -> Result<bool, ControlError> {
    let mode = match store {
        ControlStore::Postgres(pool) => {
            if ControlStore::after_rotation(pool, || {
                ControlStore::answered_within(
                    ControlStore::write_deadline(),
                    refresh(pool, location_id, report),
                )
            })
            .await?
            {
                return Ok(true);
            }
            TransactionMode::Read
        }
        ControlStore::Sqlite(_) => TransactionMode::Write,
    };
    let transaction = begin(store, mode).await?;
    let (transaction, rows) = query(transaction,
        "SELECT instance.location_id AS instance_location, instance.health_json AS report \
         FROM sqb_locations location LEFT JOIN sqb_location_instances instance ON instance.instance_id=$1 \
         WHERE location.location_id=$2 AND location.archived_at IS NULL",
        vec![Parameter::Id(report.session_id), Parameter::Id(location_id)]).await?;
    let row = rows
        .first()
        .ok_or_else(|| ControlError::Invalid("active location is required".into()))?;
    if let Some(previous) = row.get("report").filter(|value| !value.is_null()) {
        let previous: LocationHealthReport = serde_json::from_value(previous.clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        if row.get("instance_location") != Some(&json!(location_id))
            || previous.target != report.target
        {
            return Err(ControlError::Invalid(
                "location instance belongs to another scope".into(),
            ));
        }
        if previous == *report {
            commit(transaction).await?;
            return Ok(false);
        }
        if previous.event_id == report.event_id {
            return Err(ControlError::Invalid(
                "location health event ID already has different content".into(),
            ));
        }
    }
    if mode == TransactionMode::Read {
        commit(transaction).await?;
        return Ok(false);
    }
    let now = transaction.now;
    let cutoff = now - chrono::TimeDelta::seconds(LOCATION_SILENCE_SECONDS);
    let waited = transaction.seen_hold > WORK_PROGRESS_INTERVAL;
    let (mut transaction, _) = query(transaction,
        "INSERT INTO sqb_location_instances (instance_id, location_id, target, last_seen_at, health_json, target_silent_before) \
         VALUES ($1, $2, $3, $4, $5, CASE WHEN NOT $7 AND NOT EXISTS \
         (SELECT 1 FROM sqb_writer_holds WHERE singleton=1 AND ended_at>=$6) AND NOT EXISTS \
         (SELECT 1 FROM sqb_location_instances WHERE location_id=$2 AND target=$3 AND last_seen_at>=$6) THEN $6 END) \
         ON CONFLICT (instance_id) DO UPDATE SET last_seen_at=$4, health_json=$5, \
         target_silent_before=COALESCE(excluded.target_silent_before,target_silent_before), \
         last_silence_at=CASE WHEN last_seen_at<$6 AND NOT $7 AND NOT EXISTS \
         (SELECT 1 FROM sqb_writer_holds WHERE singleton=1 AND ended_at>=$6) THEN $4 ELSE last_silence_at END",
        vec![Parameter::Id(report.session_id), Parameter::Id(location_id), Parameter::Text(report.target.clone()),
             Parameter::Time(now), Parameter::Json(json!(report)), Parameter::Time(cutoff), Parameter::Boolean(waited)]).await?;
    transaction
        .changes
        .insert(Change::LocationHealth(location_id, report.target.clone()));
    commit(transaction).await?;
    Ok(true)
}

async fn refresh(
    pool: &sqlx_postgres::PgPool,
    location_id: Uuid,
    report: &LocationHealthReport,
) -> Result<bool, ControlError> {
    #[cfg(test)]
    let now = dagnet_store::store::testing::database_clock();
    #[cfg(not(test))]
    let now: Option<chrono::DateTime<chrono::Utc>> = None;
    let message = ChangeMessage::Changed {
        location_id,
        target_hash: sha256_hex(report.target.as_bytes()),
        topic: ChangeTopic::LocationHealth,
    };
    let (notified,): (i64,) = sqlx_core::query_as::query_as(
        "WITH active AS (SELECT location_id FROM sqb_locations WHERE location_id=$2 AND archived_at IS NULL FOR SHARE), \
         cutoff AS (SELECT COALESCE($4, statement_timestamp()) - $7 * interval '1 second' AS since), \
         silence AS (SELECT since FROM cutoff WHERE NOT EXISTS \
         (SELECT 1 FROM sqb_writer_holds WHERE singleton=1 AND ended_at >= since) \
         AND NOT EXISTS (SELECT 1 FROM pg_locks l JOIN pg_stat_activity a ON a.pid=l.pid \
         WHERE l.locktype='advisory' AND l.granted AND l.classid::bigint=$8 AND l.objid::bigint=$9 AND l.objsubid=2 \
         AND l.database=(SELECT oid FROM pg_database WHERE datname=current_database()) AND clock_timestamp()-a.xact_start > $10 * interval '1 second')), \
         refreshed AS (INSERT INTO sqb_location_instances AS i (instance_id, location_id, target, last_seen_at, health_json, target_silent_before) \
         SELECT $1, location_id, $3, COALESCE($4, statement_timestamp()), $5, \
         CASE WHEN NOT EXISTS (SELECT 1 FROM sqb_location_instances WHERE location_id=$2 AND target=$3 AND last_seen_at>=(SELECT since FROM cutoff)) \
         THEN (SELECT since FROM silence) END FROM active \
         ON CONFLICT (instance_id) DO UPDATE SET last_seen_at=GREATEST(i.last_seen_at, excluded.last_seen_at), health_json=excluded.health_json, \
         target_silent_before=GREATEST(i.target_silent_before,excluded.target_silent_before), \
         last_silence_at=CASE WHEN i.last_seen_at < (SELECT since FROM cutoff) AND EXISTS (SELECT 1 FROM silence) \
         THEN excluded.last_seen_at ELSE i.last_silence_at END \
         WHERE i.location_id=excluded.location_id AND i.target=excluded.target \
         AND i.health_json->>'event_id' <> excluded.health_json->>'event_id' RETURNING instance_id) \
         SELECT COUNT(pg_notify('sqb_changes_' || md5(current_schema()), $6)) FROM refreshed",
    ).bind(report.session_id).bind(location_id).bind(&report.target).bind(now).bind(json!(report)).bind(json!(message).to_string())
     .bind(LOCATION_SILENCE_SECONDS).bind(i64::from(SQLBUILD_STORE_HOST.writer_lock.0)).bind(i64::from(SQLBUILD_STORE_HOST.writer_lock.1)).bind(WORK_PROGRESS_INTERVAL.as_secs_f64()).fetch_one(pool).await?;
    Ok(notified != 0)
}
